# PBI-44 結果メモ: dilate 縦方向パスの削減と古典パイプライン高速化（1x -23.0% / 2x -54.7%）

- 実施日: 2026-12-29
- 状態: DONE（v0.4.0 として採用。publish / push は未実施）
- 測定環境: Apple Silicon（8 論理コア）、macOS、release ビルド、`examples/bench_a4`（A4 150dpi 相当 1240x1754 合成ページ）
- 関連: [PBI-45 なぜなぜ分析 30x3 ラウンド 2](2026-12-29-45-backlog-why-why-analysis-30x3-round2.md)（残存ボトルネックの根因分解と次ラウンド候補）

## 結論（先に数値）

| 指標 | 作業前 | 作業後 | 短縮率 |
|---|---:|---:|---:|
| classical-1x 中央値 | 112.7ms | **86.8ms** | -23.0% |
| classical-2x 中央値 | 124.4ms | **56.4ms** | -54.7% |
| 逐次 threads=1（1x / 2x） | 340.2ms / 未計測 | 290.2ms / 190.8ms | 1x で -14.7% |

- ユーザー確定の 20% 判定基準（1x <= 90.2ms、2x <= 99.5ms）を両方達成
- 並列 / 逐次 / batch の同一バージョン内 bit 一致は維持（テストで固定）
- v0.3.x との画素出力互換は、ユーザー明示の承認のもと v0.4.0 で切替（下記 Gate 3）

## 測定方法と確定値の全系列（誠実な記録）

- 方法: `bench_a4 --only classical-1x --runs 9` の med-of-9 を 1 セットとし、複数セット実施して安定値を採用。初回セットはウォームアップとして除外
- 確定値（外部負荷の少ない安静時）:
  - 1x: 87.77 / 86.81 / 86.68 / 86.75ms（4 セット、min 85.77〜86.67）→ 採用値 86.8ms
  - 2x: 56.10 / 56.66 / 56.43ms（3 セット）→ 採用値 56.4ms
  - 逐次: 1x 290.2ms / 2x 190.8ms（runs 5）
- 環境ノイズの記録: 本機では常時 2 プロセスが各 ~100% CPU を消費（12/22 起動のシステムフレームワーク系、起因不明・ユーザー帰宅後確認事項）。さらに計測中にブラウザが ~100% CPU で動作した時間帯があり、その間の 1x は 98〜108ms まで悪化、負荷解消後は直ちに 88ms 台へ回復した。上記の確定値は安静時のもので、負荷時の読みは +2〜20ms 変動し得る
- 中間値の履歴（作業順）:
  1. union-find + CatmullRom 2x + feather_blend 双線形化 + 小半径 dilate 適用後: 1x 約 95.5ms / 2x 約 58.2ms
  2. VHG 縦パス fusion 後: 1x 89.8〜90.7ms / 2x 56.4〜56.7ms
  3. 一時計時コード削除 + text mask 最終 reduce 並列化後: 安静時 86.8ms（上記確定値）

## 起票前提の否定（Gate 2 の最大の収穫）

- 起票時の仮定「バンド毎リングバッファ確保（r=28 で 562KB/バンド x 7 バンド、約 3.9MB/呼び出し）が支配的」は**誤謬**
- 実測: リングバッファ確保 x 7 は合計 51〜93マイクロ秒で、dilate 全体（約 3.7ms/回）の 2% 未満
- 支配していたのは deque 実装の分岐チェーン（画素あたりの半径境界判定）だった
- したがって候補 A（バッファ再利用）は効果上限 2% で不採用、候補 D（van Herk / Gil-Werman、以下 VHG）を採用

## 採用した最適化（すべて実測で採否判断）

1. **VHG 2D dilate（水平 + 垂直両パス、半径ゲート廃止）**
   - deque を廃し block = 2r+1 の prefix/suffix max で窓 max を構成。max が厳密演算のため分解によらず bit 一致
   - 2D dilate 単体（150dpi、5 回平均）: r=1 5.73 → 3.86ms、r=6 5.56 → 3.68ms、r=28 5.39 → 3.72ms。300dpi: r=1 21.37 → 15.32ms、r=28 20.95 → 14.98ms
   - 縦パスは後から fusion 改造: バンド内 down-sweep でバンド局所 prefix を作り、up-sweep で即時 emit。prefix/suffix フルプレーン 2 面と別 combine パスを廃止し、トラフィックを約 1/3 に削減
2. **小半径 direct カーネル（r <= 3）**: `dilate_max_f32_small`。拡張バンド + 水平 2r+1 tap から縦 reduce の 1 パス。該当 4 呼び出し（r1 x 2、r2、r3）が対象
3. **run ベース union-find 連結成分ラベリング**（`label_components`、despeckle と seed specks の BFS を置換）
   - 横ラン結合 + 256 行バンド並列 + バンド境界マージ。成分のラン情報とピクセル帰属はマスクの純関数なので並列化が可能
   - 実装中に 2 件の正確性バグを検出・修正（全 0 バンドでの panic、バンド境界跨ぎのマージ漏れ）。恒久テストで固定
   - despeckle 内 BFS: 4.5 → 2.79ms。効果は 1x で微増益（-0.6ms 程度）だが、BFS の共有状態逐次が消えた
4. **box_blur 縦方向の固定 256 行バンド再シード並列化**: バンド開始でスライディング窓和を再シードし、各バンドが逐次と同一の要素列を計算するため bit 一致
5. **2x リサイズの自前並列化**
   - `upscale_original_2x`: image クレート逐次 CatmullRom resize を、tap 事前計算つき Catmull-Rom 2x 分離畳み込み（row-parallel 2 パス）に置換
   - feather_blend の mask リサイズ: image クレート Triangle resize をインライン双線形サンプリングに置換
   - この 2 点が 2x の -54.7% の主体（約 35ms 相当）
6. **粒度の小さい並列化**: coarse grid scan、ht_core 変換、text mask 最終 reduce。最終 reduce の高カウントは整数なので fallback 判定は厳密、`mean_weight`（報告用統計のみ）のみバンド部分和の合算順で最終桁が変わり得る（v0.4.0 記録事項）

## 出力互換（Gate 3）と v0.4.0 リリース処理

- ユーザー明示（「互換性を犠牲にしてでも 20% 以上の高速化メリットがあるなら v0.4.0 でよい」）に基づき v0.4.0 で互換切替
- v0.3.x との画素差異の源泉: (1) 縦 box_blur のバンド再シードによる FP 加算順変更、(2) CatmullRom 2x の自前サンプラ（a = -0.5 の固定重み畳み込み）、(3) mask リサイズの Triangle → インライン双線形、(4) specks 成分のピクセル列挙順が BFS 順から scan 順へ変更、(5) `mean_weight` の部分和合算順
- 同一バージョン内の並列 / 逐次 / batch bit 一致は維持。品質不変条件（2x/1x の形状・統計不変量）は既存テストが担保
- バージョン処理: `Cargo.toml`（workspace）と `gui/src-tauri/tauri.conf.json` を 0.4.0、CHANGELOG に [0.4.0] - 2026-12-29 セクション新設。**crates.io publish / git push は未実施**（規約どおりユーザー指示を待つ）

## 検証

- `cargo test --workspace`: pass（debug / release 双方。lib 52 + CLI + GUI + e2e 10 含む全 suites 0 failed）
- `cargo clippy --workspace --all-targets -- -D warnings`: pass（0 警告）
- `cargo fmt --all -- --check`: pass
- `make ci`: pass（Python 研究テスト + CP932 文字種検査。skipped=72 は想定どおり）
- `node --check gui/dist/app.js`: pass
- bit 一致系テスト（既存 + 追加）:
  - `row_parallel_output_is_bit_identical_to_sequential`（1x/2x）、`batch_with_row_parallel_matches_single_threaded_bit_for_bit`
  - `dilate_max_f32_parallel_matches_sequential`、`dilate_max_f32_matches_brute_force_on_boundary_shapes`（block / バンド境界・退化形状 17 ケースに r1/r2/r3 の小半径パスと par/seq 一致 assert を追加）
  - `label_components_union_find_matches_reference_bfs`（7 形状 x 3 密度 x par/seq、参照 BFS オラクル対抗、新設）
  - `label_components_connects_across_band_boundaries_and_skips_empty_bands`（新設）

## 既知の既存問題（本 PBI と無関係）

- `./scripts/e2e-gui.sh` の WKWebView smoke が本環境で watchdog timeout（90 秒）する。asset 検査 / `node --check` / `cargo test -p doc-restoration-gui` / app バンドル構築 / `plutil -lint` は通過しており、smoke のみ失敗
- stash A/B でクリーン HEAD でも同一失敗を確認済み。本ラウンドの変更起因ではない。起因の切り分けは別途（ユーザー帰宅後の確認候補）

## Gate 1（GUI 実測）と宿題

- Gate 1 はユーザー確定（2026-12-29）により合成画像 + ベンチ実測で代替済み
- **帰宅後の宿題（PBI 記録済み）**: GUI 実機での体感確認。実スキャン 150dpi / 300dpi を開き、1x / 2x 復元のプレビュー待ち時間が体感でも短くなったことを確認する。あわせて常時 100% CPU の 2 プロセス（12/22 起動のシステムフレームワーク系）の起因確認と、e2e-gui smoke タイムアウトの切り分けを推奨

## 残存ボトルネックと次ラウンド

- なぜなぜ分析 30x3（3 テーマ x 30 問）を実施し、[PBI-45](2026-12-29-45-backlog-why-why-analysis-30x3-round2.md) に記録
- 共通根因は (A) f32 プレーン間のメモリトラフィック（cold DRAM 律速、warm/cold 差 5 倍を実測）と (B) analysis rest 約 12ms / classical 本体約 10ms の未分解
- 次ラウンド候補: ステージ内訳の恒久計測（criterion 化）、dilate の r4〜r7 閾値調整と明示 SIMD 水平 max の試作、scratch pool（プレーン再利用）の安全な設計評価、BilinearMap 再利用等の小粒最適化。RICE 評価は次ラウンド起票時に実施

## 追記（2026-12-30）: e2e-gui smoke タイムアウトの切り分け完了

本文「既知の既存問題」の起因を特定し、対策を実装した。

- 再現: 静穏時は 15.9〜26.0 秒で PASS。合成負荷（`yes` x 6〜8、load avg 5.2〜10.7）下では 3 試行中 1 試行が停滞し、90 秒 / 300 秒いずれの watchdog でも完了しなかった。負荷の大きさでは成否を予測できない（load 8〜10 でも 3 試行中 2 試行は PASS）
- 停滞箇所: `smoke.rs` に経過時刻付きマイルストーンログ（stderr）を追加して特定。page load Started/Finished と driver 注入が t+0.7 秒で完了しており、停滞は「注入後の JS 実行 / IPC 往復」。停滞時の app 本体と WebContent はともに 0% CPU でアイドル待ち（CPU 飢餓ではない。WebKit のメッセージ配送が非決定的に死ぬ状態）。ドライバ JS は最上位 try/catch で必ず `smoke_finish` に到達する構造のため、レポートすら書かれないのは JS が実行されていないか IPC 応答が返らない場合のみ
- 対策（環境起因のためコード側では緩和）: (1) smoke の watchdog を 90 秒 -> 300 秒（ハング検出の機能は維持）。(2) `scripts/e2e-gui.sh` に高負荷時スキップ（load >= コア数。`FORCE_GUI_SMOKE=1` で強制実行）と失敗時 1 回リトライ（`GUI_SMOKE_ATTEMPTS` で変更可）を追加。(3) マイルストーンログにより今後の停滞箇所が即座に特定できる
- 検証: 静穏時の `./scripts/e2e-gui.sh` 全体 PASS（smoke 実行を含む）、guard 条件の単体確認、負荷下 3 試行のうち 2 試行 PASS を実測
- 宿題のもう一件（常駐 100% CPU の 2 プロセス）: `ApplicationsStorageExtension` と `StorageManagementService`（12/22 04:56 起動）。ボリュームの purgeable 領域更新（`TFSVolumeInfo::UpdateReusableSpaceOnVolumes` -> CacheDelete への XPC）を 8 日間ループしている macOS ストレージ管理系プロセスで、本リポジトリのコード起因ではない。対処は macOS 再起動または該当プロセスの kill（launchd が必要時に再起動する）を推奨、判断はユーザー
- GUI 実機での体感確認は残宿題（ユーザーの目視確認が必要）

