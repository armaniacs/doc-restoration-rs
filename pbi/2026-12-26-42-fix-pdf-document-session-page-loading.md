# PBI: PDF 文書セッションによる 1 回パース・ページ読込境界

## ユーザーストーリー
複数ページのスキャン PDF を CLI や GUI で復元する開発者・オーナーとして、PDF をページごとに解析し直さず文書を 1 回開いて各ページを読み出したい、なぜならページ数の多い資料で待ち時間が増え、同じ文書を何度もパースする無駄が体感の遅さにつながっているから

## 優先度
- 研究ラウンド内順位: 4 番目
- RICE 目安: 6.0（Reach=8 / Impact=2.5 / Confidence=0.90 / Effort=3.0）
- 根拠: 2026-12-26 のコードレビューで、`restore_file` が `inspect_input` 後に各ページで `load_page` を呼び、`load_pdf_page_image` が毎回 `load_lopdf` で PDF 全体を再パースしていること、hayro フォールバックもファイルを再読込していることを確認した。GUI もページ読込で同じ経路を通る。

## ビジネス価値
- 複数ページ PDF の復元・比較・GUI ページ切替で PDF パースが文書あたり 1 回になり、ページ数×ファイルサイズの処理が解消される
- 文書セッションができ、将来のページ情報・レンダリングキャッシュ・進捗改善を載せやすい境界になる
- 既存の単一スキャン抽出・回転・ベクター混在フォールバック・エラー分類を維持する
- 測定方法: 複数ページ PDF で `InputDocument::open` が 1 回、ページ取得で再パースが 0 回であるテスト、既存 PDF E2E の出力一致

## BDD受け入れシナリオ

```gherkin
Scenario: 複数ページ PDF を復元するとき文書を 1 回だけ開いて各ページを読み出す
  Given 2 ページ以上の合成 PDF（単一スキャン画像ページとベクターページを含む）がある
  When  doc-restoration-cli の restore_file で全ページを復元する
  Then  PDF の読込・パースは文書あたり 1 回に抑えられ、全ページが従来と同じ画像・物理寸法で復元される

Scenario: GUI のページ切替と比較が同じ文書セッションを再利用する
  Given GUI で複数ページ PDF を開き、同じページのプレビューや次ページを表示する
  When  render_comparison がページ画像を必要とする
  Then  同一文書パスに対する文書セッションが再利用され、ページ切替のたびに PDF 全体を再パースしない
  And   ページキャッシュミス時のみページ画像を読み込む

Scenario: 破損・暗号化・ページ範囲外・画素上限超過のエラー境界を維持する
  Given 破損 PDF、暗号化 PDF、存在しないページ番号、画素上限を超えるページ指定がある
  When  InputDocument のオープンまたはページ読込を呼ぶ
  Then  従来と同じ AppError 種別（UnsupportedPdf / InvalidInput / ImageTooLarge 等）で明示的に失敗し、パニックや部分出力を生じない
```

## 受け入れ基準
- [ ] 共有層 `doc-restoration-cli` に `InputDocument`（PDF セッションと画像入力の列挙体）が導入され、`open` / `info` / `load_page` を提供する
- [ ] `InputDocument::open` は PDF を 1 回だけ読み込み・パースし、`info` と複数ページの `load_page` が同じセッションを再利用する。hayro フォールバックもセッション内のキャッシュ済みバイト列を使い、ページごとにファイルを再読込しない
- [ ] `restore_file`、`compare_file`、GUI の `load_page_cached` がこのセッション利用経路を通る（既存の `inspect_pdf` / `load_pdf_page_image` / `load_page` は互換ラッパとして残し、単発利用の挙動を維持する）
- [ ] 単一スキャン画像の直接抽出、回転補正、ベクター混在ページの hayro レンダリング、ページ範囲選択、物理寸法維持の出力が従来と同一である
- [ ] 破損 PDF、暗号化 PDF、ページなし、ページ範囲外、画素上限超過の既存エラー種別・メッセージ方針が変わらない
- [ ] 複数ページ PDF で PDF パース回数が 1 回であることを観測するテストがある（内部カウンタまたはセッション API のテスト）
- [ ] GUI の文書セッション保持に上限があり（パス単位の LRU 等）、ファイルを開き続けてもメモリが無制限に増えない
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 複数ページ PDF（単一スキャン・回転・ベクター混在）を CLI `restore` と `compare` で処理し、ページ数・出力画像・物理寸法・エラーなしが従来と一致することを確認する
- GUI の `render_comparison` で同じ PDF の 1 ページ目と 2 ページ目を順に表示し、ページ画像が正しく取得され、文書セッションが再利用されることを確認する

### 統合テスト
- `InputDocument::open` した PDF に対して `info()` と複数ページの `load_page()` を呼び、パース回数が 1 回であること（テスト用カウンタ）と各ページの寸法・回転・画素が従来 API と一致することを確認する
- ベクターページを含む PDF で hayro フォールバックがファイル再読込なしに動くこと、画像のみの PDF で直接抽出が使われることを確認する
- 破損 PDF、暗号化 PDF、存在しないページ、画素上限超過のエラー種別を既存 API と比較する
- `restore_file` が `inspect_input` と各ページ読込で文書を 2 回以上開かないことをテスト用フックで確認する

### 単体テスト
- `InputDocument` の形式判定（PDF/PNG/JPEG）と画像入力のページ 1 のみ許可・2 ページ目拒否の挙動
- PDF セッションのページ範囲解決と `resolve_pages` の既存境界テスト
- 文書セッションキャッシュの上限・同一パス再利用・別パス追加時の追い出し
- ページ寸法・回転・DPI 見積もりの既存単体テストがセッション経由でも同一結果になること

## 実装アプローチ
- **Outside-In**: まず複数ページ PDF のパース回数と出力一致を確認する統合テストを追加して失敗を確認する。次に `pdf.rs` に `PdfSession` と `InputDocument` を導入し、`restore_file` / `compare_file` をセッション経由へ移す。最後に GUI の文書セッションキャッシュを追加する。
- **Red-Green-Refactor**: 互換ラッパを残して既存テストを緑に保ちながら、段階的に内部呼び出しをセッションへ置き換える。ページ画像の変換処理は副作用から分離し、セッションのテストをしやすくする。

## 見積もり
4 SP（要チームでの見積もり）

## 技術的考慮事項
- 依存関係: 追加クレートなし。既存の `lopdf` / `hayro` / `tempfile` を使う
- テスタビリティ: パース回数はテスト用 AtomicUsize を内部フックとして持つか、セッション生成境界を明示して単体テスト可能にする。公開 API にテスト専用引数を足さない
- 非機能要件: PDF バイト列（hayro フォールバック用）は必要なときだけ読み込むか `Arc<Vec<u8>>` で共有し、複数ページで二重保持しない。GUI の文書セッションキャッシュは上限を設ける
- 関連 PBI: PBI-35（PDF パイプライン）、PBI-36（GUI ページキャッシュ）、PBI-41（GUI キャッシュのバイト予算）

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-26）
```bash
rg -n "load_lopdf|load_pdf_page_image|inspect_pdf|render_page_with_hayro|load_page\(" crates gui
```
確認済み事実:
- `crates/doc-restoration-cli/src/pdf.rs:58-59` の `inspect_pdf`、`pdf.rs:97-103` の `load_pdf_page_image` がそれぞれ `load_lopdf` で PDF 全体を読む
- `crates/doc-restoration-cli/src/pdf.rs:243-258` の `load_lopdf` がファイル存在確認・`Document::load`・暗号化判定を行う
- `crates/doc-restoration-cli/src/pdf.rs:481-489` の `render_page_with_hayro` がページ処理のたびに `fs::read(path)` と `Pdf::new(data)` を行う
- `crates/doc-restoration-cli/src/pipeline.rs:164` で `inspect_input`、`pipeline.rs:195` で各ページ `load_page`、`pipeline.rs:251` / `269` の `compare_file` も同様に毎回読む
- `gui/src-tauri/src/main.rs:531-537` の `inspect_document` と `main.rs:437-442` の `load_page_cached` も同じ経路を使う
- 文書セッションは未実装

### 実装手順
1. 複数ページ PDF のパース回数と既存出力一致を確認する統合テストを追加し、現状で再パースが起きる Red を確認する
2. `pdf.rs` に `PdfSession`（`lopdf::Document` と遅延キャッシュした `Arc<Vec<u8>>`）を導入し、既存の `inspect_pdf` / `load_pdf_page_image` の内部処理をセッションのメソッドへ移す
3. `pipeline.rs` に `InputDocument` を追加し、`inspect_input` / `load_page` を互換ラッパとして残す。`restore_file` と `compare_file` が文書を 1 回開いて `info` / `load_page` を呼ぶように変更する
4. `gui/src-tauri/src/main.rs` の `load_page_cached` を `InputDocument` セッションキャッシュ併用へ移す。セッションはパスキーの LRU で上限を設け、ページキャッシュとは別に管理する
5. 既存の PDF E2E・エラー・回転・ベクター混在テストを緑にし、ドキュメントと結果メモを更新する

### 落とし穴
- **ページ番号と回転の対応**: 既存の `page_geometry` は CropBox/MediaBox と `/Rotate` を処理し、単一スキャン画像抽出は回転後の寸法で画素上限を確認している。セッション化でこの順序を崩さない
- **暗号化 PDF**: `load_lopdf` は暗号化を `UnsupportedPdf` で拒否する。セッション生成時に 1 回だけ判定し、以後のページ取得で同じエラーを返す
- **ファイル変更の扱い**: セッション保持中に元ファイルが変更されるケースは既存キャッシュと同様に再読込しない。この仕様を明記し、無効化条件が必要ならパス・mtime キーを検討する
- **hayro のバイト列保持**: ベクターページを含む PDF では `Arc<Vec<u8>>` を保持するとファイルサイズ分のメモリが残る。GUI で複数文書を開く場合の上限（件数・バイト単位）を設ける
- **`Send + Sync` と並列化**: 将来 `restore_batch` と組み合わせる場合、`PdfSession` を `spawn_blocking` 間で共有する際のロック粒度に注意する。まずは呼び出し元でセッションをシリアライズし、必要以上に内部可変状態を公開しない

## Definition of Done
- [ ] 全 BDD シナリオが自動テストとして実装されパスしている
- [ ] 複数ページ PDF で文書パースが 1 回であることをテストで確認している
- [ ] 既存の PDF 直接抽出・回転・hayro フォールバック・エラー分類・物理寸法出力が一致している
- [ ] GUI の文書セッションキャッシュに上限があり、メモリが無制限に増えない
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑
- [ ] 結果メモを `pbi/` に記録し、`pbi/README.md` を更新している
