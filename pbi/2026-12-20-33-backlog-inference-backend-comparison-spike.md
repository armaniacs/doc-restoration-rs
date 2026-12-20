# PBI: 推論バックエンド比較スパイク（任意・低優先）

## ユーザーストーリー
ライブラリ開発者として、同じ ONNX モデルを `tract-onnx 0.23` と他の純 Rust 推論実装で比較したい、なぜなら既定の tract が演算子や速度で制約になる場合に、代替の根拠を持っておきたいから

## 優先度
- 研究ラウンド内順位: PBI-23 の後。任意・低優先
- RICE 目安: 0.67（Reach=4 / Impact=1.0 / Confidence=0.50 / Effort=3.0）
- 根拠: 調査メモは tract・burn・rten を候補に挙げる。既定は rten に決定済み（AGENTS.md 制約 1）。本 PBI は rten を基準に、tract と burn-onnx が代替・任意 feature として妥当かを見極める比較に位置づける。

## ビジネス価値
- tract が演算子または速度で行き詰まった場合の代替策を早く判断できる
- 測定方法: 同一 ONNX・同一入力での演算子対応、頁あたり時間、ピーク RSS、依存ツリーの純 Rust 性

## BDD受け入れシナリオ

```gherkin
Scenario: 同一 ONNX を複数の純 Rust バックエンドで実行する
  Given PBI-23 で出力した ONNX と固定入力がある
  When  tract と比較対象バックエンドで推論する
  Then  各バックエンドの演算子対応可否、出力の最大絶対誤差、頁あたり時間、ピーク RSS が表になる

Scenario: 純 Rust 制約を満たさない候補を除外する
  Given 候補の依存ツリーに C/C++ ネイティブ依存が含まれる
  When  cargo tree で依存を確認する
  Then  既定 feature の候補から除外され、任意 feature の可否として別記される
```

## 受け入れ基準
- [ ] ハーネスは `research/doc-restoration/` 配下の独立 Cargo プロジェクトに置く。製品 `Cargo.toml` を変更しない
- [ ] 比較対象は [調査レポート](../docs/research/2026-12-20-external-literature-license-survey.md) §F に基づき `tract-onnx`（0.23.11 と 0.23.12）、`rten` 0.28、`burn-onnx`（Flex）とする。`candle-onnx` は ConvTranspose・DepthToSpace・GroupNorm・LayerNorm 等が未対応のため対象外。`ort` は参考値のみで既定候補にしない
- [ ] rten は GroupNorm 非対応のため、比較用モデルは LayerNorm か InstanceNorm 構成にする。静的 shape と動的 shape の両方で測り、rten の動的 Resize 不具合（issue 1199）と burn-onnx の `auto_pad=SAME_*` 問題も再現確認する
- [ ] tract は `tract-linalg` がビルド時に `cc` で C/asm をコンパイルするため、`cargo tree` とクリーン環境のビルドで「純 Rust」の実際の範囲を記録する（AGENTS.md の表現との整合はオーナー判断）
- [ ] 出力の数値一致（tract との最大絶対誤差）を記録する
- [ ] 既定バックエンドを変更する提案がある場合は、結果メモに記載しオーナー確認を待つ（AGENTS.md の改訂を伴うため）

## テスト戦略（t_wadaスタイル）
- E2E: 小さな固定 ONNX で全バックエンドが同一出力形状を返す
- 統合: 未対応演算子で各バックエンドが明確なエラーを返し、ハーネスが失敗を表に記録する
- 単体: 誤差計算と時間計測ラッパー

## 実装アプローチ
tract のハーネス（PBI-23）を共通インターフェースに抽象化し、バックエンドを差し替えて同一計測を行う。

## 見積もり
3 SP

## 技術的考慮事項
- 依存: PBI-23、PBI-28 の F 項
- 速度比較は `--release`・単一スレッド・コールド/ウォームを区別して記録する

## Definition of Done
- [ ] 比較表と純 Rust 性の確認結果が結果メモにある
- [ ] 既定変更の提案がある場合、オーナー確認待ちとして台帳に記録されている
- [ ] 製品コードを変更していない
