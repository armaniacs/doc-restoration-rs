## 総合評価: 92/100 (ランク: S)

- レビュー対象: 未コミットのワーキングツリー差分（HEAD = main 202b1be に対して `git diff main` + 新規未追跡ドキュメント）
- 方式: 標準レビュー / 並列実行（Wave 1 5観点、Wave 2 4クラスタ16観点、Wave 3 Test Experts）
- 実行済み観点: 16（平均 91.81 -> 92）。内訳:
  - Wave 1: Red Team 90、Blue Team 95、System Architect 90、Maintainability Guardian 90、Legacy Bridge Architect 95
  - Wave 2: Documentation Architect 90、Tuning Expert 85、SRE/Ops 95、Compliance & Privacy 100、Ethics & Bias 90、API & Contract 95、Domain Logic 90、Data Integrity 95、Refactoring Evangelist 95、DX Advocate 95
  - Wave 3: Test Experts 79（追加テスト10件、小修正あり）

## 重要指摘事項（優先度順）

### [Medium] [固有] 融合 RGB blur/chroma の帯境界・並列・分離参照との bit 一致が未検証で、垂直カーネルも二重実装
- 指摘者: Blue Team Leader、System Architect、Maintainability Guardian、Tuning Expert、API & Contract Negotiator、Domain Logic Expert、Data Integrity Expert、DX Advocate
- 場所: `crates/doc-restoration/src/paper.rs:41`、`crates/doc-restoration/src/classical.rs:804`
- 影響: 256 行バンドの再シード順序を融合側が独自実装しており、単一バンド・逐次実行のテストしかなかった。将来の片側変更で出力が静かに分岐する。
- 対処: `box_blur_vertical_band` を追加して `box_blur_vertical_f32` とロジックを共有し、高さ > 256・要素数 >= 65536 の参照実装比較テスト（逐次/並列、`to_bits`）を追加した。水平 blur 実行中の同時保持プレーンも 6 本から 4 本へ削減した。
- 状態: **修正済み**（`blurred_rgb_chroma_planes_matches_separate_stages_across_bands_and_threads` 追加）

### [Medium] [固有] 新規パリティ単体テストが並列ゲートを超えず threading を検証していない
- 指摘者: Red Team Leader、Domain Logic Expert、DX Advocate、API & Contract Negotiator
- 場所: `crates/doc-restoration/src/classical.rs:1925`、`crates/doc-restoration/src/classical.rs:1955`
- 影響: `MIN_PAR_ELEMENTS = 65536` 未満のサイズのみで、`RowParallelGuard::enable()` を呼んでも逐次分岐しか通っていなかった。
- 対処: 65,536 画素以上かつ 256 行超のケース（257x257、512x300、320x300、130x513 など）を追加し、逐次・並列・参照実装の三者一致を全画素で確認した。`box_blur_*` と `parallel.rs` の新ヘルパーにも同様の並列/逐次一致テストを追加した。
- 状態: **修正済み**

### [Medium] [固有] 水平 box blur の 4 行 ILP が端領域・狭幅・大半径・縮退入力のテストを持たない
- 指摘者: System Architect、Blue Team Leader
- 場所: `crates/doc-restoration/src/classical.rs:651`、`crates/doc-restoration/src/classical.rs:1747`
- 影響: `radius >= width` で中央ループが空になる境界や `radius == 0` の挙動が未固定で、`box_blur_horizontal_f32` は `radius == 0` で debug panic し得た。
- 対処: `radius == 0 || width == 0 || height == 0` の早期 return を追加し、w ∈ {1,2,3,5,37}・r ∈ {0,1,2,3,w-1,w,w+2} の参照比較および 260x261 の並列一致テストを追加した。
- 状態: **修正済み**

### [Medium] [固有] `dilate_binary_u8` の doc コメントが実装と異なり、計算量の主張が誤り
- 指摘者: Red Team Leader、Documentation Architect
- 場所: `crates/doc-restoration/src/classical.rs:1049`
- 影響: 旧コメントは「行・列ごとのスライディング整数カウント、O(N)、1 バイト/画素」と説明していたが、実装は 64bit ワードのシフト OR で `O(radius * ceil(width/64) * height)` の語演算。
- 対処: 実装どおりのビットセット方式・計算量・非ゼロをビットとして扱う前提・ソース画素数による並列ゲートを明記した。
- 状態: **修正済み**

### [Medium] RGB 3 プレーン unpack ループが 2 ファイルに重複
- 指摘者: Refactoring Evangelist
- 場所: `crates/doc-restoration/src/classical.rs:599`、`crates/doc-restoration/src/paper.rs:41`
- 影響: 正規化式と走査順を片方だけ変更すると融合経路と非融合経路（`clamp_invented_chroma`）の出力が静かに分岐する。
- 対処: `unpack_rgb_planes` を抽出し、`blurred_rgb_planes` と `blurred_rgb_chroma_planes` の両方から使用するよう変更した。
- 状態: **修正済み**

### [Medium] テキストマスクの二値プレーンが f32<->u8 を往復し、変換が二重に残る
- 指摘者: Tuning Expert
- 場所: `crates/doc-restoration/src/mask.rs`（seed 生成）、`crates/doc-restoration/src/classical.rs:562`
- 影響: `mask.seed` が f32 プレーンを確保 → `filter_isolated_binary_specks` が u8 へ変換 → f32 で返す → mask が再び u8 へ変換、とフル解像度走査と一時確保が重複していた。
- 対処: `filter_isolated_binary_specks` の入出力を `&[u8] -> Vec<u8>` に変更し、`mask.seed` を最初から `Vec<u8>` に書き込むようにした。
- 状態: **修正済み**

### [Medium] [固有] 計測値の文書間不一致、生データ未保存、負荷スパイク除外の未開示
- 指摘者: Documentation Architect、Ethics & Bias Auditor、Legacy Bridge Architect
- 場所: `docs/research/2027-01-02-performance-techniques-survey.md`、`pbi/archive/2027-01-02-54-...-results.md`、`CHANGELOG.md`、`pbi/README.md`
- 影響: `mask.seed` が 1.72ms と 1.94ms で食い違い、交互 A/B のラウンド別生値・コマンド・結果 JSON がなく、1x の見出し数値が負荷スパイク 1 ラウンドを除外した 3 ラウンド中央値だったことを CHANGELOG / PBI 台帳 / 結果メモが明示していなかった。
- 対処: `docs/eval/2027-01-02-classical-perf-round3.md` と `-results.json` に環境・コマンド・全ラウンド生値・命令数・RSS・SHA-256・ステージ内訳を保存し、全ドキュメントの見出しを **除外なし全 4 ラウンド中央値**（1x 73.76 -> 59.70ms, -19.1%）に統一した。`mask.seed` は最終プロファイル 1.45ms に統一し、計測条件の差を明記した。800x600 の第2フィクスチャの SHA-256 一致も追加した。
- 状態: **修正済み**

### [Medium] `profile` ステージ名の削除・統合が移行注記されていない
- 指摘者: SRE/Ops Specialist（Low: Legacy Bridge Architect、API & Contract Negotiator、DX Advocate）
- 場所: `CHANGELOG.md`、`pbi/README.md`
- 影響: `profile` は公開モジュールで、`analysis.blurred_rgb` / `analysis.chroma_pointwise` / `analysis.ht_core_f32` を参照するスクリプトが出力欠落と誤認する。
- 対処: 旧 -> 新の対応（`analysis.blurred_rgb` + `analysis.chroma_pointwise` -> `analysis.blurred_rgb_chroma`、内側に `analysis.blurred_rgb_vertical`、`analysis.ht_core_f32` 削除、他は不変）を CHANGELOG Notes と PBI 台帳へ追記した。
- 状態: **修正済み**

## コンフリクト調整結果

- 融合 chroma のテスト不足・垂直カーネル二重実装に関し、テスト追加だけでなく System Architect の判断を優先し、`box_blur_vertical_band` への実装共有まで実施した。これにより Maintainability / Data Integrity の懸念も同時に解消。
- 計測値の食い違いは、最終再計測（全 4 ラウンド、除外なし）を単一の一次データ（`docs/eval/2027-01-02-classical-perf-round3-results.json`）として採用し、全ドキュメントをそこへ揃えることで解消した。

## 対象外としてスキップした観点

UI Expert、Accessibility Advocate、i18n Expert、FinOps Consultant、Edge & Mobile Strategist、Supply Chain & Dependency Sentinel

- 理由: 変更は Rust コアの性能最適化と開発者向けドキュメントのみで、UI/CSS/ARIA/ロケール、クラウド課金、モバイル/PWA、依存定義・ロックファイルの変更を含まない。

## 未完了の観点

なし

## 補足（Low 指摘の扱い）

- `map_row_bands3` / `for_row_bands_fixed2` の長さ検査を `assert!` 化し、単体テストを追加済み（Red / Blue / API / DX の Low）。
- `dilate_binary_u8` の二値性を型で強制しない点（Domain Logic / Data Integrity の Low）は、現行呼び出し元がすべて `{0,1}` プレーンであることをコメントで明記し、恒久的な契約は今後の型設計課題として残した。
- 4 行 ILP と並列コンビネータの定型重複（Refactoring の Low）は、参照テストの追加とコメントで安全側に倒し、追加の抽象化は見送った。
