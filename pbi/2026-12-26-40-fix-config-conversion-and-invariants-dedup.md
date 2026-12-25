# PBI: 設定変換・タイル不変条件・画像プリミティブの単一化

## ユーザーストーリー
保守担当の開発者として、CLI フラグ・GUI 設定・復元リクエスト・キャッシュキーへの変換と、タイル規則や画像計算の基本部品をそれぞれ 1 箇所で定義したい、なぜなら同じ設定が複数経路で変換されていると、新項目追加時に片側だけ更新されて古いキャッシュや不整合な検証が生まれるから

## 優先度
- 研究ラウンド内順位: 2 番目（Quick Win）
- RICE 目安: 3.8（Reach=6 / Impact=1.5 / Confidence=0.85 / Effort=2.0）
- 根拠: 2026-12-26 のコードレビューで、`RestoreOptions` 構築の CLI 内重複、`MethodChoice::Onnx` から `ModelSpec` への二重変換、GUI キャッシュキーの手組み列挙、タイル検証の三重定義、双一次補間と色度ブラー計算の重複、テスト用 ONNX ビルダーと合成ページ生成の重複を確認した。

## ビジネス価値
- 設定項目を 1 箇所追加すれば CLI・GUI・検証・キャッシュキーへ一貫して反映され、キャッシュ不整合バグを防げる
- タイル境界ルールや画像補間の修正が 1 箇所で済み、エラー種別の互換性も保てる
- テストフィクスチャの重複が減り、モデル形式や合成ページの修正が一括で反映される
- 測定方法: 重複していた変換・検証・数値計算の単体テスト、CLI/GUI の既存テスト全緑、重複コードの削減箇所数

## BDD受け入れシナリオ

```gherkin
Scenario: CLI の restore と compare が同じ設定から同じ復元リクエストを生成する
  Given 同じ倍率・方式・領域・強度・despeckle・紙地白化の指定がある
  When  restore 用と compare 用のオプション構築経路から復元リクエストを生成する
  Then  生成された RestoreRequest の全フィールドが一致する

Scenario: ONNX 方式の検証と実行が同じ解決結果を使い、不正設定を同じ境界で拒否する
  Given 不正な SHA-256、tile_size、overlap、または欠落モデルパスを含む ONNX 設定がある
  When  RestoreOptions の検証と復元リクエスト生成を呼び出す
  Then  どちらも同一の変換関数を通り、不正な値は従来と同じエラー種別で失敗する
  And   正常な設定では実行時に同じ ModelSpec が使われる

Scenario: GUI のプレビューキャッシュキーが正規化設定の全関連項目から導出される
  Given GUI の設定に対して倍率・方式・強度・despeckle・紙地白化・領域・DPI・モデルパスのいずれか 1 つを変更する
  When  プレビューキャッシュキーを生成する
  Then  変更ごとに必ず異なるキーになり、同一設定では同じキーになる
  And   新規設定項目を追加した際にキー生成側の手動更新漏れが起きない構造になっている

Scenario: タイル不変条件と画像プリミティブの重複実装が共通化され、既存の結果とエラーを維持する
  Given tile_size が 8 未満または overlap が tile_size / 2 以上の設定がある
  When  ModelSpec 検証とマニフェストエントリ検証を実行する
  Then  両者とも共通のタイル検証規則で拒否し、それぞれ従来の InvalidInput / ModelLoadError を返す
  And   双一次補間と色度ブラーの共通ヘルパ出力は既存実装と許容誤差内で一致する
```

## 受け入れ基準
- [ ] CLI の `Restore` と `Compare` で重複していた `RestoreOptions` 構築処理が共有関数 1 つに統合され、両サブコマンドの生成結果が同一であることをテストで確認する
- [ ] `MethodChoice::Onnx` から `ModelSpec` を組む処理が共有メソッド 1 つになり、`RestoreOptions::validate` と `build_request_for_method` の両方がそれを使う
- [ ] GUI の `PreviewCacheKey` は手書き文字列の列挙ではなく、正規化済み設定値（または `RestoreOptions` から導出したハッシュ可能な型）から生成される。プレビューに影響する全項目の変更で別キーになるテストがある
- [ ] `tile_size >= 8` と `overlap < tile_size / 2` の検証が 1 箇所に集約され、`ModelSpec::validate` は `InvalidInput`、`ModelEntry::validate` は `ModelLoadError` の既存エラー種別を維持する
- [ ] `sample_bilinear` / `upsample_bilinear_f32` と、RGB ブラー＋色度計算の重複が内部モジュールの共通ヘルパに統合され、既存テストの出力が一致する
- [ ] テスト用の極小 ONNX ビルダー（`onnx.rs` と `tests/restoration_e2e.rs`）と合成ページ／PDF ビルダー（GUI テストと `smoke.rs`）が共有モジュールに統合され、重複定義が残らない
- [ ] 外部から見た CLI/GUI/ライブラリの挙動、エラー variant、復元画素に変更がない
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- CLI の `restore` と `compare` を同一入力・同一設定で実行し、復元結果またはサマリーのページ数・出力ファイル名が従来と一致することを確認する
- GUI の既存 IPC JSON 契約テストと `render_comparison` テストが、キャッシュキー変更後も同じレスポンス形状・キャッシュヒット動作を示すことを確認する

### 統合テスト
- `RestoreOptions` の CLI 経路・GUI DTO 経路から生成した復元リクエストが同じ設定で一致する
- 正規化設定の各フィールドを 1 つずつ変えたときに GUI プレビューキャッシュキーがすべて異なり、同一設定では繰り返し同じキーになる
- `ModelSpec::validate` と `ModelEntry::validate` の境界値（tile_size 8/7、overlap が tile/2 未満/以上）とエラー variant を確認する
- マニフェスト検証と `to_model_spec_in_dir` の既存 E2E が変わらず通る

### 単体テスト
- 共通化したタイル検証関数の境界値テスト（tile=8 overlap=0/4、tile=16 overlap=7/8、tile=7）
- 共通化した双一次補間ヘルパの既存実装との一致テスト（同サイズ、拡大、端、空入力）
- 共通化した RGB ブラー＋色度計算ヘルパが既存のクランプ／保護判定と同等の値を返すテスト
- 共有 ONNX ビルダーと合成ページビルダーを使う各テストが引き続き同一モデル・同一画像を生成するテスト

## 実装アプローチ
- **Outside-In**: まず CLI/GUI の設定変換一致テストとキャッシュキー変更検知テストを追加して失敗を確認する。次に共有変換型とキャッシュキー導出を実装し、最後に内部の重複部品を共有ヘルパへ移して既存テストで回帰を確認する。
- **Red-Green-Refactor**: 挙動を変えないリファクタリングとして進め、共通化のたびに既存テストを実行する。テスト資産の統合は独立したコミットに分ける。

## 見積もり
2 SP（要チームでの見積もり）

## 技術的考慮事項
- 依存関係: なし。追加クレートは不要
- テスタビリティ: キャッシュキーはハッシュ可能な正規化構造体として単体テスト可能にする。GUI に依存しない共有層側の型でテストできる範囲を優先する
- 非機能要件: 変換処理は軽量で、ホットパス（ページごとの復元呼び出し）に文字列シリアライズを追加しない。既存の `RestoreOptions` の serde 表現は壊さない
- 関連 PBI: PBI-35（CLI オプション）、PBI-36（GUI）、PBI-39（マスク経路）、PBI-41（GUI キャッシュ）

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-26）
```bash
rg -n "RestoreOptions|MethodChoice::Onnx|PreviewCacheKey|cache_method_key" crates gui
rg -n "tile_size < 8|overlap >=|validate_tiling" crates/doc-restoration/src
rg -n "sample_bilinear|upsample_bilinear_f32|minimal_onnx|make_synthetic_exam_page" crates gui
```
確認済み事実:
- `crates/doc-restoration-cli/src/main.rs:217-235` と `main.rs:268-284` で `RestoreOptions` 構築（preset、despeckle、background）が重複している
- `crates/doc-restoration-cli/src/options.rs:116-128` と `options.rs:141-152` で `MethodChoice::Onnx` から `ModelSpec` を組む処理が二重化している
- `gui/src-tauri/src/main.rs:145-245` が文字列から列挙体を独自パースし、`main.rs:225-244` の手書き `cache_method_key` と `main.rs:90-99` の `PreviewCacheKey` 列挙でキャッシュキーを組んでいる
- `types.rs:166-179`、`tiling.rs:29-42`、`manifest.rs:134-147` にタイル境界検証が三重定義されている
- `classical.rs:369-402` と `paper.rs:38-67` に双一次補間、`restorer.rs:267-284` と `paper.rs:356-379` に RGB ブラー＋色度計算の重複がある
- テスト用 ONNX ビルダーは `onnx.rs:277-404` と `tests/restoration_e2e.rs:50` 以降、合成ページ／PDF 生成は `gui/src-tauri/src/main.rs:804-851` と `smoke.rs:54-88` に重複している
- 統合は未実施

### 実装手順
1. まず CLI の restore/compare 生成結果一致と、GUI キャッシュキー変更検知のテスト（または共有層での正規化キーテスト）を追加して Red を確認する
2. `doc-restoration-cli` の `options.rs` に `RestoreOptions` 構築ヘルパと `MethodChoice::to_model_spec` を追加し、`validate` / `build_request_for_method` / CLI `main.rs` をそこへ寄せる
3. GUI の `GuiSideOptions` から正規化した設定型を作り、`PreviewCacheKey` をその型から導出する。`cache_method_key` の手書き文字列は廃止する
4. `types.rs` / `tiling.rs` / `manifest.rs` のタイル検証を 1 つの crate 内部関数へまとめ、呼び出し側で既存エラー型にラップする
5. 双一次補間と色度ブラーを crate 内部モジュールへ移して呼び出し箇所を差し替え、既存の画素テストと保護テストを緑にする
6. テスト用 ONNX ビルダーと合成ページ／PDF ビルダーを `#[cfg(test)]` の共有モジュールへ統合し、`cargo test --workspace` を確認する

### 落とし穴
- **エラー variant の維持**: タイル検証を共通化すると共通関数のエラー型が 1 つになる。`ModelSpec::validate` は `InvalidInput`、`ModelEntry::validate` は `ModelLoadError` を返す現行契約を維持し、メッセージのテストがある場合は文言も合わせる
- **GUI のキャッシュキー項目**: DPI は `f32` なので `to_bits()` を使い、NaN や同値の扱いを既存どおりにする。`jpeg_quality` はプレビューに影響しないためキーに含める必要があるかを明示して決める
- **serde 互換**: `RestoreOptions` の serde 名前や GUI の camelCase 契約を変えない。共有型化にあたっては IPC JSON 契約テストが破らないようにする
- **テスト資産の可視性**: GUI のテストヘルパを共有する場合、本番バイナリにテストコードを含めない（`#[cfg(test)]` または feature 分離）
- **過剰共通化**: 「変わる理由が同じ」ものだけをまとめる。特に GUI と CLI の表示ラベルなど、見た目が似ているだけの文字列を安易に共有化しない

## Definition of Done
- [ ] 全 BDD シナリオが自動テストとして実装されパスしている
- [ ] 重複していた設定変換・不変条件・数値ヘルパ・テストフィクスチャが共有定義に置き換わっている
- [ ] 外部挙動・エラー variant・復元画素に変更がない
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑
- [ ] 結果メモを `pbi/` に記録し、`pbi/README.md` を更新している
