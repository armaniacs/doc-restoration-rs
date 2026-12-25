# PBI: 文字マスク推定の単一経路化と実使用マスクの再利用

## ユーザーストーリー
GUI で目視評価する開発者・オーナーとして、画面に表示される文字マスクが実際の復元ブレンドに使われたものと一致してほしい、なぜなら text-first の保護確認を信用できず、despeckle 有効時に表示と実際の合成がずれると誤判定のもとになるから

## 優先度
- 研究ラウンド内順位: 最優先（Quick Win）
- RICE 目安: 9.6（Reach=8 / Impact=2.0 / Confidence=0.90 / Effort=1.5）
- 根拠: 2026-12-26 の大局的コードレビューで、本体の復元は despeckle 後の画像からマスクを推定する一方、公開 `Restorer::estimate_text_mask` と CLI/GUI プレビューは生画像から独立に再推定していることを確認した。目視評価ツールの診断精度に直結し、実装規模は小さい。

## ビジネス価値
- GUI のマスクオーバーレイと CLI/ライブラリの診断マスクが、実際のブレンドに使われたマスクと画素単位で一致する
- マスク表示付きプレビューで同じ推定を 2 回行っていた無駄をなくし、体感待ち時間を減らす
- マスク推定の前処理変更が 1 箇所で済み、despeckle や保護ガードの仕様変更に追従しやすくなる
- 測定方法: 復元結果の画素が変更前と同一であること、preview API のマスク統計と実使用マスクの一致テスト、プレビューあたりのマスク推定回数（1 回）のテスト

## BDD受け入れシナリオ

```gherkin
Scenario: text-first の復元結果から実際にブレンドへ使った文字マスクを取得できる
  Given despeckle が有効な古典復元の設定と、文字領域を含む合成ページ画像がある
  When  Restorer で text-first 復元を実行する
  Then  返却された実際使用マスクは、ブレンドに使われたマスクと一致し、マスク統計とも整合する
  And   復元画像の画素結果は変更前と同一である

Scenario: プレビュー表示は復元本体のマスクを再利用し、独立推定を行わない
  Given 同じページ画像と text-first 設定がある
  When  preview_page をマスク付きで呼び出す
  Then  返却マスクは同じ復元呼び出しで使われたマスクと画素単位で一致する
  And   プレビュー処理内で文字マスク推定が追加実行されない

Scenario: マスクを使用しないモードでは実使用マスクを返さず、既存のエラー境界を維持する
  Given RegionPolicy が FullPage または Original の要求、またはサイズ不一致の CustomMask がある
  When  Restorer とプレビュー API を呼び出す
  Then  FullPage/Original では実使用マスクが None として扱われ、GUI はオーバーレイを表示しない
  And   サイズ不一致の CustomMask は従来どおり InvalidInput を返し、極小画像でもパニックしない
```

## 受け入れ基準
- [x] `RestorationResult` または同等の復元 API から、実際にブレンドへ使われた `Option<GrayImage>` を取得できる。`TextPrioritized` は使用マスク、`CustomMask` は渡されたマスク、`FullPage` と `Original` は `None` を返す
- [x] `Restorer::restore_image` 内の前処理（despeckle、輝度計算、ハルフトーンガード、マスク推定）が 1 つの内部計画段階にまとまり、使用マスクを再利用する
- [x] `preview_page(include_mask=true)` は復元本体の使用マスクを返し、`Restorer::estimate_text_mask` を二重に呼ばない
- [x] GUI の `render_comparison(include_mask=true)` はレスポンス構築時に別経路の `estimate_text_mask` を呼ばず、実使用マスクを表示用オーバーレイへ変換する。`FullPage` ではオーバーレイを表示しない
- [x] 既存の `Restorer::estimate_text_mask` 公開 API は後方互換として残し、内部の共通前処理ヘルパを利用する（despeckle を伴わない生画像に対する従来の振る舞いを維持）
- [x] 復元画像の画素結果・フォールバック判定・エラー種別は変更前と一致する（`FullPage` の GUI オーバーレイ非表示は意図した仕様変更としてテストで固定する）
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- GUI の `run_render_comparison` を despeckle 有効・text-first・include_mask 有効で実行し、`maskDataUrl` が復元で使われたマスクから生成されていること、`FullPage` では `maskDataUrl` が `None` になることを確認する
- CLI の `restore` と `preview_page` で同一入力から復元・マスク統計が取得でき、既存の CLI E2E 出力が変わらないことを確認する

### 統合テスト
- `preview_page(include_mask=true)` が返すマスクと、同じ `RestoreOptions` で取得した実際使用マスクが画素単位で一致する（despeckle 有効・無効の両方）
- `RegionPolicy::CustomMask` で渡したマスクがそのまま実使用マスクとして返り、サイズ不一致は `InvalidInput` のまま失敗する
- `RegionPolicy::FullPage` と `RestorationMethod::Original` で実使用マスクが `None` になる

### 単体テスト
- 内部の前処理計画ヘルパが文字領域ありページで使用マスクと `MaskStats` を返し、マスクの高重み画素比率が統計 `text_pixel_ratio` と一致する
- despeckle 有効時に、旧 `estimate_text_mask` 生画像経路と本体利用マスクが異なり得るケースを再現し、変更後は本体利用マスクが唯一の正になることを固定する
- プレビューのマスク推定呼び出し回数をテスト用フックで数え、マスク付きプレビューで復元 1 回分のみであることを確認する
- 1x1、4x3 などの極小画像でパニックしない

## 実装アプローチ
- **Outside-In**: まず `preview_page` / GUI の「表示マスク = 実使用マスク」の統合テストと、despeckle 有効時の不一致再現テストを書いて失敗を確認する。次に `RestorationResult` へ使用マスクを追加し、`restorer.rs` の前処理を計画型ヘルパへまとめて Green にする。
- **Red-Green-Refactor**: 画素結果が変わらないことを既存のゴールデン比較（同一入力の raw 比較）で固定しながら、`mask.rs` / `restorer.rs` / `pipeline.rs` / GUI の重複を順に整理する。

## 見積もり
2 SP（要チームでの見積もり）

## 技術的考慮事項
- 依存関係: なし。追加の外部クレートは導入しない
- テスタビリティ: マスク推定呼び出し回数は `#[cfg(test)]` の AtomicUsize などの内部フックで観測できるようにし、公開 API にはテスト専用引数を追加しない
- 非機能要件: 追加メモリは使用マスク 1 枚分（1x グレースケール）。2x 表示時は既存の `feather_blend` と同じく表示側で拡大する。公開構造体へのフィールド追加は semver 上の影響があるため CHANGELOG と API 注記に記録する
- 関連 PBI: PBI-34（コアライブラリ）、PBI-36（GUI マスク表示）、PBI-41（GUI プレビューキャッシュ）

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-26）
```bash
rg -n "estimate_text_mask|estimate_text_mask_with_halftone|mask_stats|preview_page" crates gui
```
確認済み事実:
- `crates/doc-restoration/src/restorer.rs:50-59` の公開 `estimate_text_mask` は生画像を `mask::estimate_text_mask` に渡し、輝度とハルフトーンガードを再計算している
- `crates/doc-restoration/src/restorer.rs:86-127` の本体は classical の despeckle 後 `working_rgb` から `estimate_text_mask_with_halftone` を呼んでおり、公開 API と経路が異なる
- `crates/doc-restoration-cli/src/pipeline.rs:132-135` の `preview_page` は `restore_image` 後に `restorer.estimate_text_mask` を再度呼んでいる
- `gui/src-tauri/src/main.rs:552-561` は include_mask 時に右側画像から独立に再推定しており、プレビューキャッシュヒット時も毎回実行、`full-page` でも推定している
- 単一経路化の実装は未着手。既存の `RestorationResult` にマスク画像は含まれていない

### 実装手順
1. Phase 0 の結果を踏まえ、まず統合テスト（despeckle 有効時の表示マスク一致、FullPage の None、CustomMask の返却、サイズ不一致エラー）を追加して Red を確認する
2. `restorer.rs` に前処理計画（working_rgb、lumas、halftone guard、mask、stats）を返す内部ヘルパを導入し、`restore_image` と `estimate_text_mask` が同じ前処理部品を使うようにする
3. `RestorationResult` に実使用マスクを追加し、`restore_image` の分岐（TextPrioritized / CustomMask / FullPage / Original、fallback 時）で正しいマスクを設定する
4. `pipeline.rs` の `preview_page` を実使用マスクの返却に切り替え、GUI の `run_render_comparison` もそのマスクをオーバーレイ化する経路へ変更する。`FullPage` はオーバーレイを出さないようにする
5. 既存テスト・追加テストを緑にし、復元画像の画素同一性、マスク推定回数、ドキュメント（README の API 例と CHANGELOG）を更新する

### 落とし穴
- **fallback 時の挙動**: 文字領域なしでフォールバックした場合、マスクは全ゼロ/未使用として扱う。実使用マスクを `Some(全ゼロ)` にすると GUI が空オーバーレイを表示してしまうため、`fallback_triggered` との整合をテストで固定する
- **Original 方式の扱い**: `Original` は `TextPrioritized` 指定時でも背景パスへ落ちる。マスクを推定しても使わないので、使用マスクは `None` とする
- **2x の座標系**: 実使用マスクは 1x 入力解像度。GUI の表示枠は物理座標同期なのでリサイズは CSS に任せる。サーバ側で 2x に拡大してマスク画素数を増やさない
- **公開 API 互換**: `RestorationResult` のフィールド追加は外部の構造体リテラルに影響する。ワークスペース内の利用箇所を検索し、リリースノートに明記する
- **FullPage の表示差分**: これまで `full-page` でもマスクが表示されていたため、UI テストや手動手順の期待値を更新する。復元画像は変えない

## Definition of Done
- [x] 全 BDD シナリオが自動テストとして実装されパスしている
- [x] 復元画像の画素結果が変更前と同一であることをテストで確認している（FullPage のマスク非表示は仕様として固定）
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js` が全緑
- [x] README / CHANGELOG の API 記述とマスク表示仕様を更新している
- [x] 結果メモを `pbi/` に記録し、`pbi/README.md` を更新している
