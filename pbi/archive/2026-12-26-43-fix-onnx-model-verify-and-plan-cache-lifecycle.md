# PBI: ONNX モデル検証とプランキャッシュのライフサイクル分離

## ユーザーストーリー
`pdfukei` など外部アプリから ONNX モデルを共有 `Restorer` で複数ページ処理する開発者として、モデルの検証は解決時に 1 回だけ行い、安定した検証済みモデルと推論プランをページごとに再読込・再ハッシュ・重複ビルドせず再利用したい、なぜなら多ページ処理で無駄な I/O と CPU が増え、並列バッチの初回だけ高コストなプラン構築が重複して走るから

## 優先度
- 研究ラウンド内順位: 5 番目（最後）
- RICE 目安: 3.2（Reach=6 / Impact=2.5 / Confidence=0.85 / Effort=4.0）
- 根拠: 2026-12-26 のコードレビューで、`PlanCache::acquire` がキャッシュ参照前にモデル全体を読み込み SHA-256 を計算し、`restore_image` が `get_or_build` と `run_tiled` で 2 回 `acquire` していること、plan 構築がロック外で並列重複し得ること、`ModelSource::Bytes` が検証ごとに clone されること、マニフェスト検証後に再検証していることを確認した。検証タイミングの仕様変更を伴うため影響度は高いが難易度も高く、最後に着手する。

## ビジネス価値
- 複数ページ ONNX 復元でのページあたりモデル読込・SHA-256 計算・バイト clone が消え、`restore_batch` と外部アダプタの性能が安定する
- 冷キャッシュ並列実行時に高コストな `build_plan` が 1 回だけになり、初回の CPU・メモリ急増と競合書き込みを防げる
- 検証済みバイト列を固定して推論に使うことで TOCTOU を避け、モデル完全性の境界が明確になる
- 測定方法: ページあたりのモデル読込・SHA 計算回数のテスト、並列 cold cache でのプラン構築回数テスト、既存 ONNX E2E の出力一致

## BDD受け入れシナリオ

```gherkin
Scenario: 1 回のモデル解決で検証済みバイト列を固定し、複数ページで再利用する
  Given 極小の 1x または 2x ONNX モデル（パス指定またはバイト列指定）がある
  When  同じ Restorer で複数ページを OnnxModel 方式で復元する
  Then  モデルの読込と SHA-256 検証は最初の解決時に 1 回だけ行われ、2 ページ目以降は検証済みのメモリ上バイト列とプランが再利用される
  And   各ページの推論出力は従来のタイル推論結果と一致する

Scenario: 冷キャッシュの並列バッチでも高コストなプラン構築が 1 回に抑えられる
  Given キャッシュが空の Restorer と、既定の並列度設定がある
  When  restore_batch で同じ ONNX モデルの複数ページを同時に復元する
  Then  同一キーのプラン構築は 1 回だけ実行され、全ページがエラーなく復元される
  And   キャッシュには同一キーのプランが 1 エントリだけ存在する

Scenario: モデル改ざん・欠落・サイズ不一致・倍率不一致の失敗境界を維持する
  Given SHA-256 不一致、欠落パス、サイズ不一致、または告知倍率と実際のグラフ形状が不一致のモデルがある
  When  Restorer の warmup または restore_image を呼ぶ
  Then  フォールバック判定より前に ModelLoadError で failing fast し、パニックや暗黙のネットワーク取得を起こさない
  And   検証後に元ファイルが差し替えられても、その Restorer セッションは解決時に検証したバイト列を使い続ける（セッション固定の仕様としてテストで固定する）
```

## 受け入れ基準
- [x] 検証済みモデル資産（SHA-256、バイト列の `Arc`、タイル・倍率・形状情報）と最適化済み実行プランのキャッシュが分離される
- [x] `ModelSpec` の解決は 1 回行われ、`restore_image` の事前検証と `run_tiled` 内の再取得が二重にモデルを読込・ハッシュしない。2 ページ目以降はキャッシュヒット時にファイル読込と SHA-256 を再実行しない
- [x] `ModelSource::Bytes` は検証時に 1 回だけ所有権を取り込み、ページごとに `Vec<u8>` を clone しない
- [x] プランキャッシュの同一キー構築は単一フライトになり、並列 `restore_batch` で複数ページが同時に到着しても `build_plan` が 1 回だけ実行される
- [x] フォールバック判定より前にモデル検証が失敗する現行の fail-fast 挙動を維持し、欠落・SHA 不一致・倍率不一致・出力形状不一致で `ModelLoadError` を返す。検証後にファイルが差し替えられた場合は解決時点の検証済みバイト列をセッション内で使い続ける仕様をテストで固定し、README/API 注記に明記する
- [x] `ModelManifest::to_model_spec_in_dir` で検証済みの資産を `Restorer` が再読込・再ハッシュしない経路（または互換を保った任意の解決 API）を用意し、既存のマニフェスト API とエラー種別は維持する
- [x] CLI 共有層の復元経路が ONNX モデルの解決をページごとに繰り返さない（必要なら `warmup`/事前解決を利用する）
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test --doc` が全緑

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 既存の極小 ONNX 1x/2x 合成モデルを使い、`Restorer` で 2 ページ以上を `restore_image` と `restore_batch` で復元し、出力画素・寸法・キャッシュヒットが従来と一致することを確認する
- 既存の `restoration_e2e.rs` の SHA-256 検証・warmup・倍率不一致テストが変わらず通ることを確認する

### 統合テスト
- テスト用フックでモデル読込回数と SHA-256 計算回数（または `resolve_model` 呼び出し回数）を数え、2 ページ復元で解決が 1 回だけであることを確認する
- テスト用フックで `build_plan` 回数を数え、冷キャッシュの並列 `restore_batch`（threads=2 以上）で 2 ページを同時実行しても構築が 1 回であることを確認する
- `ModelSource::Bytes` で復元を繰り返し、検証済みバイト列が共有され追加 clone が起きないことをテスト用の割り当てカウンタまたは内部 API の所有権設計で確認する
- マニフェスト検証済みモデルを Restorer に渡す経路で再ハッシュが起きないこと、改ざん・サイズ不一致は従来どおり `ModelLoadError` になることを確認する

### 単体テスト
- モデル解決の単位テスト: SHA 一致、SHA 不一致、空バイト列、欠落パス、ディレクトリ解決（`model.onnx`）、期待倍率とグラフ形状不一致
- プランキャッシュのキー分離（sha256、tile_size、scale の各差異）と同一キー再利用、`use_plan_cache=false` 時の非キャッシュ挙動
- 単一フライトの競合テスト: 同一キーの同時要求で構築結果が全員に共有され、失敗時は待機側も同じエラーを受け取る
- 検証済みバイト列固定の仕様テスト: 解決後に元ファイルを差し替えて再復元してもセッションは解決時バイト列を使い、新しい Restorer では新ファイルを検証・拒否する

## 実装アプローチ
- **Outside-In**: まず「2 ページ復元で解決が 1 回」「並列 cold cache で構築が 1 回」の統合テストをテスト用フック付きで追加して失敗を確認する。次に `onnx.rs` の `acquire` を検証済みモデルと単一フライトのプラン取得に分け、`restorer.rs` の呼び出し経路を置き換える。最後にマニフェスト検証済み資産の再利用と README の検証仕様を更新する。
- **Red-Green-Refactor**: fail-fast の既存テストを先に固定し、検証タイミング変更が外部から見て意図どおりになるようにする。公開 API の後方互換を保ちながら、内部の `PlanCache` をスレッド安全な単一フライト構造へ整理する。

## 見積もり
5 SP（要チームでの見積もり）

## 技術的考慮事項
- 依存関係: 追加クレートなし。`std::sync::OnceLock`、`Arc`、`Mutex` で単一フライトを実装するか、既存依存の範囲で実現する
- テスタビリティ: 読込回数・SHA 計算回数・プラン構築回数は `#[cfg(test)]` の AtomicUsize フックで観測し、本番 API にはテスタビリティ用の引数を追加しない。並列競合テストは barrier やフックで決定的に再現する
- 非機能要件: 検証済みモデルのバイト列は `Arc<Vec<u8>>` として Restorer 単位で共有し、ページ数に比例して増やさない。キャッシュは従来どおりキーごとに 1 プラン。モデル重みはリポジトリにコミットせず、テストは極小合成 ONNX をコード生成する既存方針を守る
- 関連 PBI: PBI-25（公開ライブラリ・マニフェスト）、PBI-34（ONNX 推論）、PBI-26（`pdfukei` 統合で `restore_batch` を使う例）

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-26）
```bash
rg -n "PlanCache|get_or_build|run_tiled|load_and_verify_model_bytes|to_model_spec_in_dir|warmup|restore_batch" crates gui
```
確認済み事実:
- `crates/doc-restoration/src/onnx.rs:163-193` の `acquire` は毎回 `load_and_verify_model_bytes(spec)` を呼んでからキャッシュを参照し、ロック外で `build_plan` を実行、挿入時に上書きしている
- `crates/doc-restoration/src/onnx.rs:25-47` の `load_and_verify_model_bytes` はファイル読込＋SHA-256 計算を行い、`ModelSource::Bytes` では `raw.clone()` している
- `crates/doc-restoration/src/restorer.rs:71-81` の事前検証 `get_or_build` と `restorer.rs:151-156` の `run_tiled` で 1 ページにつき `acquire` が 2 回呼ばれる
- `crates/doc-restoration/src/restorer.rs:191-213` の `restore_batch` は既定 `threads=0` で `par_iter` を実行するため、冷キャッシュ時に複数ページが同時に `build_plan` へ入り得る
- `crates/doc-restoration/src/manifest.rs:241-247` の `to_model_spec_in_dir` はサイズ・SHA を検証した後、パス指定の `ModelSpec` を返しており、`Restorer` がロード時に再度読込・検証する
- `crates/doc-restoration-cli/src/pipeline.rs:187-201` は `restore_batch` や `warmup` を使わず逐次 `restore_image` を呼ぶ。`examples/pdfukei_adapter.rs:59-86` は `warmup` と `restore_batch` を使う
- ライフサイクル分離は未実装

### 実装手順
1. Phase 0 の結果を踏まえ、2 ページ復元での解決回数、並列 cold cache でのプラン構築回数、検証後ファイル差し替え時のセッション固定、既存 fail-fast テストを追加して Red/現状把握を行う
2. `onnx.rs` に内部 `VerifiedModel`（sha256、`Arc<Vec<u8>>`、tile/scale）と `resolve_model(spec)` を導入し、検証を 1 回に集約する。`load_and_verify_model_bytes` は必要な互換内部関数として整理する
3. `PlanCache` を「キーごとに単一フライトでプランを構築する」構造へ変更する（`Mutex<HashMap<Key, Arc<OnceLock<Result<Arc<TractPlan>, ...>>>>>` など）。構築失敗時のエラー共有と poison 時の扱いを決めてテストする
4. `Restorer::restore_image` の OnnxModel 分岐で事前に 1 回だけ resolve し、`run_tiled` には検証済みモデルと plan ハンドルを渡す。`warmup` も同じ解決経路を使う
5. `ModelManifest` 検証済み資産を再利用できる API（例: `VerifiedModel` を公開するか、`to_model_spec_*` が検証済みハンドルを返す任意経路）を検討し、既存 API の後方互換とエラー種別を保つ。CLI 共有層の ONNX 復元経路もリクエストごとに再解決しないよう調整する
6. 既存 ONNX E2E・例・ドキュメントを緑にし、README のモデル検証タイミング（解決時 1 回・セッション固定）と結果メモを更新する

### 落とし穴
- **fail-fast とフォールバックの順序**: 現在はテキスト領域なしでフォールバックする場合でもモデル検証を先に失敗させる（`restorer.rs:79-80` のコメント）。検証を遅延すると壊れたモデルが黙ってフォールバックされる事故になるため、必ずフォールバック判定前に解決する
- **セッション固定の仕様変更**: 現行はページごとに再読込・再ハッシュするため、ファイル差し替えが次ページで検出される。変更後は Restorer セッションが解決時バイト列を固定する。これは仕様変更として受け入れ基準・テスト・ドキュメントに明記し、必要なら「ファイル変更検出」は別機能として扱う
- **単一フライトのエラー共有**: 構築中のスレッドが panic した場合に待機側が永久ブロックしないよう、`OnceLock` と `Mutex` の扱いを決める。`build_plan` は `Result` を返すので失敗結果を待機側へ共有する形にする
- **キャッシュキー**: `PlanKey` は SHA-256、`tile_size`、`scale` のみ。`overlap` は実行時のタイル分割・結合に影響し plan 自体には影響しないが、キーに含める必要がないことをテストとコメントで明示する
- **`use_plan_cache=false`**: キャッシュ無効指定時の挙動（毎回構築かプランのみ非保存か）を既存仕様と合わせ、検証済みバイト列の固定と混同しない
- **重みの非コミット**: テストは既存のコード生成極小 ONNX を使い、実モデルや `.onnx` ファイルを追加しない

## Definition of Done
- [x] 全 BDD シナリオが自動テストとして実装されパスしている
- [x] ページあたりのモデル読込・SHA-256 検証が 1 回の解決にまとまり、並列 cold cache でもプラン構築が 1 回であることをテストで確認している
- [x] 既存の fail-fast・SHA/形状/倍率エラー・マニフェスト API の後方互換が維持されている
- [x] README/API 注記にモデル検証タイミングとセッション固定仕様を記載している
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test --doc` が全緑
- [x] 結果メモを `pbi/` に記録し、`pbi/README.md` を更新している
