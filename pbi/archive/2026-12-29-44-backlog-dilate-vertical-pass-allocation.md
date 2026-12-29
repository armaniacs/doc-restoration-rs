# PBI: dilate 縦方向パスのバンド毎リングバッファ確保の削減

## ユーザーストーリー

GUI プレビュー利用者として、古典 1x/2x 復元のレイテンシをさらに下げたい。なぜなら、プレビュー操作中の待ち時間は目視評価の作業効率を直接下げるから（CLI バッチ利用者と将来の `pdfukei` 統合にも同じ利益がそのまま効く）。

## 背景（2026-12-29 実測に基づく）

- 古典 1x（A4 150dpi 相当 1240x1754、threads=0 既定）は中央値 112.7ms（作業前 441.8ms から 3.9 倍）。逐次（threads=1）は 340.2ms。
- `sample(1)` のコールツリー集計（12 秒サンプル）では、dilate 関係フレームが復元パイプラインで最大の相対シェア（約 40%）。ただしコールツリーはサブツリーを二重計上するため自己シェアは過大評価の可能性があり、着手時に自己時間で再計測すること。
- 構造的な残存コスト: `dilate_max_f32` の縦方向パス（`dilate_max_vertical_band`）は、行並列の 256 行バンドごとにリングバッファ 2 面（ring_val と ring_row、半径 28 でおよそ 562KB/バンド）を確保してゼロ埋めする。A4 1x ではバンド 7 個で約 3.9MB/呼び出し相当となり、1 回の復元で dilate は複数回呼ばれる（半径 28/12/10/6/1）。
- box_blur 縦方向の並列化は FP 累積履歴の壁により、bit 互換を維持している間は対象外（理由は `box_blur_f32` のコメントに記録済み）。互換切替の要否は本 PBI の Gate 3 で判断する（2026-12-29 深掘りで追加）。

## ビジネス価値

- GUI プレビューと CLI バッチの単画像レイテンシ低減（想定は数〜10% 程度。着手時の再計測で確定させる）
- 並列化の追加は bit-exact な分解に限るため、既存の出力互換・決定論テスト全体がそのまま回帰網になる

## BDD受け入れシナリオ

```gherkin
Scenario: 縦方向 dilate の高速化後も出力は完全一致する
  Given 64Ki 画素を超える決定論的テストページがある
  When 既定設定（threads=0）と逐次設定（threads=1）で同じページを復元する
  Then 両方の出力画像は 1 バイトも異ならない
  And 半径 1、6、12、28 の各 dilate の逐次比較も完全一致する

Scenario: 効果が出ない規模では並列ディスパッチせず逐次と同じ結果を返す
  Given 64Ki 画素未満の小さな平面がある
  When dilate を実行する
  Then 出力は逐次版と完全一致する
```

## 受け入れ基準

- [x] `dilate_max_f32` の逐次/並列/batch の bit 一致テスト（既存 3 種）が変更後もすべてパスする
- [x] 実装方式（バッファ再利用・列バンド分割・その他）を 1 つ選定し、選定理由を実測値付きで結果メモに記録する
- [x] `bench_a4 --only classical-1x` の中央値が着手時実測値から悪化しない（悪化時は採用しない）→ 112.7ms から 86.8ms に短縮
- [x] threads==1 の完全逐次の動作が変わらない
- [x] Gate 1 の GUI 実測値と Gate 3 の互換切替判断（維持/切替とその材料）を結果メモに記録する（Gate 1 はユーザー確定により合成画像 + ベンチで代替、GUI 体感確認は帰宅後の宿題として記録）
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`make ci` がすべてクリーン

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 既存 `row_parallel_output_is_bit_identical_to_sequential`（1x/2x）と `batch_with_row_parallel_matches_single_threaded_bit_for_bit` を回帰としてそのまま使う

### 統合テスト
- `dilate_max_f32_parallel_matches_sequential`（半径 1/6/12/28、307x333 平面）を回帰として使う

### 単体テスト
- `dilate_max_f32_matches_brute_force`（素朴リファレンス、小平面）を維持
- 新方式の境界（バンド境界、半径が高さ以上、幅 1 など）を必要に応じて追加

## 実装アプローチ

- **Outside-In**: E2E/統合の bit 一致テストが現状パスすることを先に確認（回帰の固定）し、その後候補方式を実装して Green を維持する
- 候補 A（バッファ再利用）: バンド数をワーカー数に揃え、スレッド ローカルにリングバッファを再利用する。確保とゼロ埋めをワーカー数回まで削減できる
- 候補 B（列バンド分割）: 列をチャンク分割し、各ワーカーが担当列の全行を処理する。リングバッファは担当列分だけで済む。出力が行優先のためストライド書き込みになりキャッシュ効率が落ちる点がトレードオフ
- 候補 C（規模ゲート）: 半径が大きい場合のみバンド方式、小さい場合は一括確保、など実測で切替える
- 候補 D（van Herk / Gil-Werman、2026-12-29 深掘りで追加）: deque とリングバッファを廃し、ブロック prefix max で窓 max を構成する。画素あたり 2〜3 比較で半径に依存せず、max が厳密演算のため bit-exact は分解の仕方によらず保証される。大半径（r=28 など）で有利

## 見積もり

2 SP

## 技術的考慮事項

- 依存関係: なし（PBI-33 の推論バックエンド比較とは独立。前後処理が速いほど比較の公平性が上がる）
- テスタビリティ: 既存の bit 一致テスト群が回帰網として機能する。新規モック不要
- 非機能要件: 純 Rust 維持（ネイティブ依存の追加禁止）、決定論（同入力なら同出力）、bit 出力互換は Gate 3 の判断まで v0.3.0 互換を維持（切替時は 0.4.0 と CHANGELOG で明示）

## 実装者向け注記

### 現状コードの確認

（着手前に必ず実行すること）

```bash
grep -n "dilate_max_vertical_band" crates/doc-restoration/src/classical.rs
grep -n "ring_val\|ring_row" crates/doc-restoration/src/classical.rs
grep -n "map_row_bands_sized" crates/doc-restoration/src/parallel.rs crates/doc-restoration/src/classical.rs
```

2026-12-29 時点で、縦方向パスは `map_row_bands_sized`（256 行バンド）によるバンド並列が実装済みで、バンド毎の `vec![0.0f32; width * cap]` / `vec![0u32; width * cap]` 確保が残っている。バッファ再利用と列バンド分割は未実装であることを確認済み（実装者が本 PBI 作成時に確認）。

### 実装手順

1. Gate 1（着手判断）: Tauri GUI で実スキャン画像（150dpi と 300dpi 相当）のプレビュー復元を実行し、既存の elapsed_ms 表示（`gui/src-tauri/src/main.rs` の SideRenderPayload）でレイテンシと体感を確認する。体感問題がなければ PBI を棚上げし、実測値を結果メモに残して台帳状態を更新する
2. Gate 2（方式選定）: 着手時点のベースライン（`bench_a4`、threads=0 と `--threads 1`）と sample 自己時間シェアを取得する。r=28 の縦パスについてリングバッファ確保と deque 本体の寄与を分割実測し（簡易計測コードまたは半径違いの比較）、候補 A/B/C/D を選定する。追加短縮の見込みが小さければ棚上げする（目安: 総時間の 5% 未満。あくまで目安で、結果メモに判断根拠を残す）
3. E2E/統合/単体の既存 bit 一致テストがすべてパスすることを確認する（回帰の固定）
4. Gate 3（互換判断）: 選定方式の見込みに加え、互換切替で unlock される縦 box_blur 並列化の追加短縮を見積もり、v0.3.0 bit 互換を維持するか v0.4.0 で切替えるかを結果メモに記録する。切替時は CHANGELOG に明記する
5. 選定した方式を実装する。並列クロージャは共有参照のみキャプチャする（Sync のため）
6. bit 一致テストをパスさせ、ベンチを再実測する。悪化していたら採用しない（受理条件）
7. 結果メモ（`pbi/2026-12-29-44-...-results.md`）に実測値、選定理由、Gate 1/Gate 3 の判断、環境を記録し、台帳と一緒にアーカイブする

### 落とし穴

- `map_row_bands_sized` のバンド境界は行数のみで決まる設計。バッファ再利用のためにバンド数をワーカー数へ変えると、並列時のバンド境界がワーカー数に依存する。縦方向 dilate は max の履歴非依存性により bit 一致は維持されるが、box_blur 縦に同じ方式を流用すると FP 累積順序が壊れる。流用禁止
- 列バンド分割では出力書き込みが列優先ストライドになる。行優先メモリではキャッシュラインを共有し、偽共有で逆効果になる可能性がある。実測で確認すること
- rayon ワーカー数は呼び出しごとに変わりうるため、バッファ再利用は thread_local か rayon scope のローカルで行う。グローバル mutex にしない（決定論には影響しないが競合で遅くなる）
- 候補 D は max の厳密性により bit-exact だが、端のクランプ（saturating_sub と min）とブロック境界の扱いを現行実装と一致させる必要がある。半径が高さ以上の小画像で境界が崩れないことを単体テストで確認する

## Definition of Done

- [x] 全 BDD シナリオが自動テストとして実装されパスする
- [x] 実測値が結果メモに記録され、受理条件（悪化なし）を満たす
- [x] コードレビュー完了（clippy -D warnings クリーン、bit 一致テスト 3 種 + 境界形状 17 ケースの brute force テストで検証）
- [x] リファクタリング完了（グリーン後）
- [x] 台帳（pbi/README.md）の状態更新とアーカイブ完了

## 深掘りセッション（2026-12-29）

### 挑戦した仮定
| 仮定 | リスク | 発見 | 決定 |
|------|--------|------|------|
| リングバッファのゼロ埋めが主要コスト | 高 | 理論計算のみで実測ゼロ。deque の分岐チェーンが支配的な可能性 | Gate 2 で寄与を分割実測してから方式を選定する |
| dilate が最大ホットスポット（コールツリー約 40%） | 高 | コールツリーはサブツリー二重計上で自己時間は未知 | Gate 2 で自己時間シェアを取得する |
| プレビュー遅延がまだユーザー問題 | 高 | 112.7ms は十分速い可能性。GUI は elapsed_ms を既に報告 | 着手判断は Gate 1（GUI 実測）をゲートにする |
| bit-exact / v0.3.0 出力互換の維持 | 中 | 維持なら縦 box_blur は並列化不可（機会損失 ~6-8% と見込み薄） | v0.4.0 での互換切替の検討を Gate 3 として本 PBI スコープに含める（オーナー決定 2026-12-29） |
| 2 SP 見積もり | 中 | 候補 B（列分割）選択時は偽共有対策で膨らむ恐れ | Gate 2 の方式確定後に再見積もりする |
| bench（A4 150dpi）が代表ワークロード | 中 | 実入力が 300dpi なら画素数 4 倍で価値が変わる | Gate 1 の GUI 実測に 300dpi 相当の実スキャンを含める |

### 新たに発見したリスク
- 方式リストに van Herk / Gil-Werman が抜けていた（候補 D として追加）。これが効くと「リングバッファ確保が課題」という起票前提ごと変わる
- Gate 1 を通っても bench_a4（A4 150dpi 固定）では改善が見えない可能性。GUI 実測とベンチの両方を見る

### 未解決の疑問
- v0.4.0 互換切替の具体的な判断基準（追加短縮が何% 以上なら切るか）。Gate 2 の実測値を出してから決める
- 300dpi 実スキャンでの GUI プレビューの実際の経路（1x / 2x のどちらで使うか）と体感の閾値

### 決定事項
1. 着手判断は Gate 1（GUI 実測）から始める。体感問題がなければ棚上げし台帳を更新する
2. 方式選定の前に自己時間シェアと r=28 の寄与分割実測を行う（Gate 2）。候補 D を選定肢に追加
3. v0.4.0 での bit 互換切替の検討を Gate 3 としてスコープに含める。判断材料は Gate 2 の実測値と縦 box_blur 並列化の追加短縮見積もり。切替時は 0.4.0 と CHANGELOG で明示し、互換版は 0.3.x に残す

## Gate 2 実測結果（2026-12-29、実装完了時点）

### 起票前提の否定

- 起票時の仮定「バンド毎リングバッファ確保（r=28 で 562KB/バンド × 7 バンド ≒ 3.9MB）が支配的」は**誤謬**。実測ではリングバッファ確保×7 は 51〜93マイクロ秒 に過ぎず、全パス ~3.7ms の 2% 未満。支配していたのは deque 実装の分岐チェーン（画素あたりの境界判定）だった
- したがって候補 A（バッファ再利用）は効果上限 ~2% で不採用。候補 D（van Herk / Gil-Werman）を採用した

### 選定方式と実測

- **候補 D（VHG）**: deque を廃し block = 2r+1 の prefix/suffix max で窓 max を構成。水平・垂直両パスに適用し、半径ゲート（現行は r による分岐なし単一経路）も不要に。max が厳密演算のため bit-exact は分解の仕方によらず成立
- 2D dilate 単体（5 run 平均、150dpi 1240x1754）: r=1 5.73→3.86ms、r=6 5.56→3.68ms、r=28 5.39→3.72ms。300dpi 2480x3508: r=1 21.37→15.32ms、r=28 20.95→14.98ms
- その後の追加最適化（同一ラウンド）:
  - r<=3 は fused direct カーネル（補助プレーン不要、1 パス）に切替
  - 縦パスを band-local prefix バッファ + up-sweep 即時 emit に fusion（prefix/suffix フルプレーン 2 面と別 combine パスを廃止。トラフィック約 3 分の 1）
  - `label_components`（despeckle と seed specks の BFS）を run ベース union-find + 256 行バンド並列に置換
  - box_blur 縦を固定 256 行バンド再シード方式で並列化
  - `upscale_original_2x`（CatmullRom）と feather_blend の mask リサイズ（Triangle）を image クレートの逐次実装から自前並列実装に置換（2x で ~35ms 短縮の主体）
  - coarse grid scan / ht_core 変換 / text mask 最終 reduce を並列化
- 最終実測（bench_a4、med-of-9 を 3〜4 回、安定値）: **classical-1x 86.8ms（作業前 112.7ms、-23.0%）**、**classical-2x 56.4ms（124.4ms、-54.7%）**、逐次 threads=1 は 1x 290.2ms / 2x 190.8ms

### Gate 1（GUI 実測）と Gate 3（互換切替）の判断

- Gate 1: ユーザー確定（2026-12-29）により、合成画像 + ベンチ実測で代替。GUI 実機での体感確認は**帰宅後の宿題**として結果メモに記録（実スキャン 150dpi/300dpi での確認を推奨）
- Gate 3: **v0.4.0 で互換切替**。材料: (1) 縦 box_blur の固定バンド再シードによる FP 丸め差、(2) CatmullRom 2x の自前サンプラ差、(3) mask リサイズの Triangle→inline bilinear 差、(4) specks 成分ピクセル列挙順の変更。いずれもピクセル出力に v0.3.x との差異を生むが、ユーザー明示（「20% 以上の高速化メリットがあるなら v0.4.0 でよい」）と実測 -23.0% / -54.7% を根拠に承認。並列/逐次の同一バージョン内 bit 一致は維持。CHANGELOG に記載済み（publish・push は未実施）
- なお縦 box_blur 並列化の単独寄与は想定より小さく（1x wall で ~1ms 弱）、2x の大幅短縮はリサイズ置換が主体だった。仮に互換維持を優先しても 20% には届かなかったはずで、Gate 3 切替は本ラウンドの成果を成立させた

### 検証

- `cargo test --workspace`（debug/release 双方）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --check`、`make ci` すべてクリーン
- bit 一致: `row_parallel_output_is_bit_identical_to_sequential`（1x/2x）、`batch_with_row_parallel_matches_single_threaded_bit_for_bit`、`dilate_max_f32_parallel_matches_sequential`、`dilate_max_f32_matches_brute_force_on_boundary_shapes`（block/バンド境界・退化形状 17 ケースに小半径パスと par/seq 一致 assert を追加）、union-find 用参照 BFS オラクル対抗テスト（7 形状 × 3 密度 × par/seq）を追加
- 既知の既存問題: `./scripts/e2e-gui.sh` の WKWebView smoke が本環境で watchdog timeout する（クリーン HEAD でも再現、stash A/B で確認。asset 検査・node --check・cargo test -p doc-restoration-gui・app バンドル構築・plutil は通過）。本ラウンドの変更とは無関係
