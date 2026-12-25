# PBI: GUI プレビューの画像データ境界整理とバイト予算キャッシュ

## ユーザーストーリー
GUI で大きなスキャンページを目視比較する開発者・オーナーとして、プレビューと差分表示が無駄な画像エンコード往復と過大なメモリ保持をせずに応答してほしい、なぜなら 2x プレビューを何ページも切り替えると待ち時間とメモリ使用量が膨らみ、比較操作が重くなるから

## 優先度
- 研究ラウンド内順位: 3 番目
- RICE 目安: 6.0（Reach=7 / Impact=2.0 / Confidence=0.85 / Effort=2.0）
- 根拠: 2026-12-26 のコードレビューで、GUI が PNG data URL 文字列を内部キャッシュ兼画像搬送路にし、差分計算のために自分の出力を再デコードしていること、キャッシュが件数上限のみで値全体を clone していることを確認した。

## ビジネス価値
- 差分オーバーレイ生成時に PNG エンコード→base64→デコードの往復がなくなり、大きなページでのプレビュー応答が速くなる
- プレビューキャッシュのメモリ上限がページサイズに左右されず予測可能になり、低メモリ環境でも画像を開き続けやすい
- 画像処理ロジックが表示用文字列（data URL）から分離され、差分計算や将来のメタデータ表示を単体テストしやすくなる
- 測定方法: 差分計算の入力が `RgbImage` 直接参照であるテスト、キャッシュ総バイト数が予算を超えないテスト、既存の差分比率・出力画像の一致

## BDD受け入れシナリオ

```gherkin
Scenario: 差分オーバーレイがエンコード済み文字列の再デコードなしで生成される
  Given サイズの異なる左右の復元済み RGB 画像がある
  When  include_diff 付きで比較プレビューを生成する
  Then  差分オーバーレイと変更画素比率は従来と一致し、内部の差分計算は PNG data URL をデコードしない
  And   左右のサイズが異なる場合は左に合わせてリサイズされる既存挙動を維持する

Scenario: プレビューキャッシュが値全体の clone を避け、総バイト予算で古いエントリを追い出す
  Given バイト予算を小さく設定したプレビューキャッシュがある
  When  予算を超えるサイズのプレビューを複数挿入し、その後既存キーを取得する
  Then  キャッシュの総バイト数は予算を超えず、古いエントリから追い出される
  And   取得時に大きな data URL 文字列の clone ではなく参照カウントの共有（Arc）が返る

Scenario: プレビュー失敗やキャンセル時も既存のエラー境界と部分ファイル非残存を維持する
  Given 破損した PNG data やキャンセル要求、または巨大ページがある
  When  プレビュー生成・書き出しを実行する
  Then  GUI は従来どおりユーザー向けエラー文字列を返し、書き出しキャンセル時は部分ファイルを残さない
```

## 受け入れ基準
- [ ] GUI の内部キャッシュ値は `Arc<RenderedSide>`（メタデータ＋`Arc<RgbImage>`）相当になり、キャッシュ取得時に payload 全体や画像バイト列を clone しない
- [ ] 差分計算 `diff_to_rgba_overlay_png` 相当は `RgbImage` 同士を直接受け取り、`decode_png_data_url` で自分の PNG 出力を読み直さない。PNG data URL へのエンコードは Tauri 応答の最終境界で 1 回だけ行う
- [ ] `BoundedCache` は件数上限に加えて総バイト予算を持ち、挿入後に総バイト数が予算を超えない。ページキャッシュとプレビューキャッシュの両方に適用するか、少なくともプレビューキャッシュに適用する
- [ ] 出力される `ComparePreviewResponse` の JSON 形状（`dataUrl`、`width`、`height`、`elapsedMs`、`textPixelRatio`、`fallbackTriggered`、`fallbackReason`、`maskDataUrl`、`diffDataUrl`、`diffChangedRatio`）は変更前と同一である
- [ ] `diff_changed_ratio` と差分オーバーレイの色・透明度は従来のテストケースと一致する
- [ ] `AppState` の手動フィールド再構築を減らし、共有ハンドルを clone する構造にする（フィールド追加時の更新漏れ防止）
- [ ] 既存の IPC JSON 契約テスト、キャンセルテスト、mask オーバーレイテストが全緑
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- GUI の `render_comparison` を include_diff 有効で実行し、差分比率・差分 PNG の透過背景・色（暗い領域はマゼンタ、白化領域はシアン）が既存テストと一致することを確認する
- `render_comparison` を 2 回呼び、キャッシュヒット時に同じ `Arc<RgbImage>` ポインタが再利用され、応答形状が一致することを確認する
- 書き出しキャンセルの既存テストが変わらず部分ファイルを残さないことを確認する

### 統合テスト
- 小さなバイト予算の `BoundedCache` に複数エントリを挿入し、件数上限未満でも予算超過時に最古エントリが追い出され、総バイト数が予算以下であることを確認する
- 異なるサイズの左右画像で差分計算を直接呼び、リサイズ・透明度・比率が従来と一致することを確認する
- mask オーバーレイ生成が `Arc<RgbImage>` の実使用マスクから直接行われ、data URL 経由でないことを確認する

### 単体テスト
- `BoundedCache` の LRU 更新・同一キー上書き・予算境界（ちょうど予算、1 バイト超過、単一エントリが予算より大きい場合の扱い）を確認する
- バイト数見積もり関数（`RgbImage` の width * height * channels、メタデータ文字列、data URL 長）の単体テスト
- `diff_to_rgba_overlay_png` 相当の透明画素、閾値 0.025、変化比率 0、空画像の境界テスト

## 実装アプローチ
- **Outside-In**: まず `render_comparison` の差分一致・キャッシュ再利用・予算追い出しの統合テストを追加して失敗を確認する。次に内部キャッシュの値型を `Arc<RenderedSide>` に変え、差分計算を画像直接入力へ変更して Green にする。
- **Red-Green-Refactor**: 応答 JSON が変わらないことを既存の IPC 契約テストで固定し、PNG data URL 化を応答境界へ押し出す。キャッシュのバイト予算は内部ポリシーとして定数を明示する。

## 見積もり
3 SP（要チームでの見積もり）

## 技術的考慮事項
- 依存関係: `std::sync::Arc` のみで実現でき、追加クレートは不要
- テスタビリティ: 差分計算とキャッシュを Tauri コマンドから独立した純関数・構造体として単体テスト可能にする。Tauri 層は IPC 変換と spawn_blocking のみに保つ
- 非機能要件: 2x A4 プレビューでもメモリ上限がページ数・entry 数に依存して増え続けないよう、プレビューキャッシュとページキャッシュに明示的な総バイト予算を設ける。既定値は既存の体感とメモリ使用を実測してから決め、根拠を結果メモに残す
- 関連 PBI: PBI-36（GUI 実装）、PBI-39（マスク再利用）、PBI-40（キャッシュキー正規化）

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-26）
```bash
rg -n "BoundedCache|SideRenderPayload|decode_png_data_url|diff_to_rgba_overlay_png|PAGE_CACHE_LIMIT|PREVIEW_CACHE_LIMIT" gui/src-tauri/src/main.rs
```
確認済み事実:
- `gui/src-tauri/src/main.rs:28-29` に件数上限 `PAGE_CACHE_LIMIT=8` / `PREVIEW_CACHE_LIMIT=12` があり、バイト予算はない
- `gui/src-tauri/src/main.rs:47-51` の `BoundedCache::get` が `V: Clone` の値を毎回 clone し、`main.rs:469-505` が `SideRenderPayload` を clone して挿入している
- `gui/src-tauri/src/main.rs:563-567` が差分計算前に `decode_png_data_url(&left.data_url)` / `decode_png_data_url(&right.data_url)` で自分の PNG data URL を再デコードしている
- `gui/src-tauri/src/main.rs:593-599` が `AppState` をフィールド列挙で再構築している
- この境界整理とバイト予算キャッシュは未実装

### 実装手順
1. まず差分一致・キャッシュ再利用（Arc ポインタ）・予算追い出しの統合テストを追加して Red を確認する
2. `RenderedSide { image: Arc<RgbImage>, ... }` と応答用 DTO を分離し、`render_side_cached` が `Arc<RenderedSide>` を返すようにする。キャッシュ取得は `Arc::clone` のみにする
3. `diff_to_rgba_overlay_png` を `RgbImage`（および `Arc<RgbImage>`）入力へ変更し、PNG data URL 化は `ComparePreviewResponse` を組み立てる最終段でだけ行う。既存の `decode_png_data_url` はテスト検証用に限定する
4. `BoundedCache` に `max_bytes` と `size_of(&V)` の計測関数を追加し、挿入・上書き・追い出しで総バイト数が予算を超えないようにする。単一エントリが予算より大きい場合は保存せず応答だけ返す方針を明示する
5. `AppState` を共有ハンドル構造体の clone に整理し、Tauri コマンドのテストと clippy を通す

### 落とし穴
- **Arc の strong count とポインタ比較**: `Arc::ptr_eq` でキャッシュヒットを確認するテストは、挿入時に別の Arc を作らないようにすること。`insert` は受け取った Arc をそのまま入れる
- **差分の座標系**: 2x と 1x を比較する場合、既存は左のサイズに右をリサイズしている。この挙動を変えず、比率計算の総画素数も左右リサイズ後の左サイズ基準で維持する
- **data URL の base64 サイズ**: バイト予算は文字列長ではなく展開後メモリも意識する。少なくとも PNG バイト列・base64 文字列・画像バッファの主要部分を計測対象にし、単位をテストで固定する
- **キャンセルフラグ**: 書き出しの `cancel_flag` は既存どおり共有する。プレビュー処理をキャッシュ化しても、書き出しキャンセルの挙動を変えない
- **テスト専用デコード関数の残存**: 本番経路から `decode_png_data_url` への依存が消えたことを grep またはモジュール境界で確認する

## Definition of Done
- [ ] 全 BDD シナリオが自動テストとして実装されパスしている
- [ ] GUI 応答 JSON 形状・差分出力・キャンセル挙動が変更前と一致する
- [ ] キャッシュが総バイト予算を超えないことをテストで確認している
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑
- [ ] 結果メモを `pbi/` に記録し、`pbi/README.md` を更新している
