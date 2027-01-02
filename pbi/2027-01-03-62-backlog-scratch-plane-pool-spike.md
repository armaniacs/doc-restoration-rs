# PBI: scratch プレーン再利用（プール）の安全な設計評価スパイク

## ユーザーストーリー

CLI / GUI 利用者として、複数ページ復元時のページフォールトとピーク RSS をさらに下げたい。なぜなら 2027-01-02 ラウンドで中間プレーン削減により 1x peak RSS を約 169.8MB -> 約 141.6MB に下げたが、まだ各ステージで `vec![0.0; w*h]` のフル解像度 f32 プレーンを繰り返し確保・解放しており、ページあたり数十回の大規模確保が残っているから。

## 背景

- `pbi/README.md` の PBI-46 由来候補「scratch pool（プレーン再利用）の安全な設計評価（unsafe 対効果）」が未着手。
- 現状はステージごとに 8.7MB（1240x1754）前後の `Vec<f32>` を新規確保している。`Vec` のゼロ初期化・初回タッチのページフォールトが積み重なる可能性があるが、実測はまだない。
- 安全性の観点で `Vec::with_capacity + set_len` は未初期化参照の UB になり得るため、`MaybeUninit` または所有権が明確な安全なプール設計が必要。
- スパイクで「効果があるか」「どの層（公開 API 変更の有無）で成立するか」を判定してから本実装 PBI に進む。

## ビジネス価値

- 複数ページバッチ処理や GUI の連続プレビューでページフォールト・アロケータ圧力を減らせる可能性。
- 効果が薄ければ不採用として記録し、不要な unsafe 導入を防ぐ。
- 既存の出力 bit 一致・並列契約を維持したままの評価手順を確立する。

## BDD受け入れシナリオ

```gherkin
Scenario: プール案は出力ビットと公開 API を変えない
  Given bench_a4 の古典 1x/2x 入力がある
  When 試作した scratch 再利用経路で復元する
  Then 出力 SHA-256 が現行と完全一致し、公開関数シグネチャと既存テストが変わらない

Scenario: 効果とコストが定量で比較される
  Given 同一環境の before/after バイナリ（1 ページ単発と複数ページ連続）がある
  When 交互 A/B、/usr/bin/time -l（instructions / peak RSS / page faults）、cargo test 時間を計測する
  Then 単発/連続それぞれの wall・RSS・ページフォールト改善と保守性コストを表にし、採否基準を満たすか判定する

Scenario: 安全性の懸念が検証される
  Given 試作が未初期化メモリや unsafe を含む場合
  When cargo miri（利用可能なら）または境界テストを実行する
  Then UB・未初期化読み出しがなく、パニックやエラー時に安全にドロップされる
```

## 受け入れ基準

- [ ] まずページフォールト・アロケーション回数・RSS の実測ベースラインを取得（1 ページ単発、複数ページ連続 `restore_batch` など）
- [ ] 試作は少なくとも 1 つの安全な案（例: ステージローカルの再利用、`Vec<MaybeUninit<f32>>` の正しい使用、バッファ所有権を明示した内部 `Workspace`）を実装し、効果を測定
- [ ] `unsafe` を使う場合は安全性コメント・境界条件テスト・可能なら Miri 実行結果を記録。unsafe 対効果が合わなければ不採用
- [ ] 出力 bit 一致（1x/2x SHA-256、既存テスト全件）と並列/逐次一致を維持
- [ ] 交互 A/B 4 ラウンド + `/usr/bin/time -l` の結果を表にし、採否を決定（採用時は本実装 PR/PBI 化、不採用時は理由と数値を記録）
- [ ] 公開 API（`pub` の型・関数）を変えずに成立する設計を優先。API 変更が必要なら本実装前に別途相談事項として記録
- [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `make ci` がクリーン（試作を残す場合）

## テスト戦略（t_wadaスタイル）

### 単体/統合
- プール獲得・解放・再利用の単体テスト（サイズ違い、連続確保、エラー時ドロップ）。
- 既存の bit 一致・並列/逐次テスト全件。

### E2E
- `bench_a4 --hash` 1x/2x。
- 複数ページ連続復元（同じ `Restorer` で `restore_image` を複数回呼ぶ）の RSS 推移を計測。

### 性能
- `/usr/bin/time -l` の maximum resident set size、page faults、instructions retired。
- 単発（1 ページ）と連続（10 ページ相当）で効果が異なる点に注意し、両方を記録。
- ビルド/テスト時間や依存追加も確認。

## 実装アプローチ

- **スパイク分離**: まず現状のページフォールト・アロケーション計測を行い、再利用の効果見込みを確認。
- 案 1: 各ステージ内でローカルに再利用できるプレーンだけを明示的にバッファ 2 本の ping-pong にする（unsafe 不要）。
- 案 2: `Workspace` 構造体を `Restorer` または呼び出しスレッドに持たせ、`Vec<f32>` の capacity を再利用する。
- 案 3: グローバル thread-local プール（Rayon ワーカー含む）。ただし TLS とメモリ保持量のトレードオフ、リエントランシー、複数 `Restorer` の並行実行を検証。
- 採否基準は「安全な方法で wall 改善、または peak RSS/page faults が意味的に改善し、複雑さ・unsafe が許容範囲」。改善がノイズ内なら不採用。

## 見積もり

2 SP（スパイク。本実装が決まった場合も 1 SP 程度で収まる設計を目指す）

## 技術的考慮事項

- 依存関係: なし（必要なら `rayon` の既存機能のみ）。
- `Vec::with_capacity` + `set_len` は未初期化 `f32` 参照を作るため UB になり得る。`MaybeUninit` を使う場合でも `as_ptr` 経由の初期化完了前に `&[f32]` を作らない。
- グローバルプールはテストの並行実行や複数 `Restorer` で容量が膨らみ続ける可能性があるため、上限・最大サイズ・クリア条件を設計する。
- `profile` feature のゼロコスト性と `cargo test` の並列実行に影響しないこと。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
grep -rn "vec!\[0.0f32; \|vec!\[0u8; \|vec!\[0.0; " crates/doc-restoration/src | wc -l
grep -rn "fn restore_batch" crates/doc-restoration/src/restorer.rs
sed -n '1,140p' crates/doc-restoration/src/restorer.rs
```

PBI-55 で `blurred_rgb_chroma_planes` は同時保持プレーンを 6->4 本に削減済み。`box_blur_vertical_f32` は `box_blur_vertical_band` を共有。これらを壊さないこと。

### 実装手順
1. ベースライン: 単発/連続復元で `time -l`（RSS, page faults, instructions）と wall を取得。
2. 案 1（安全・ローカル再利用）で試作し bit 一致と計測。
3. 効果が不足なら案 2（Workspace）を検討。unsafe が必要なら最小範囲 + 安全性コメント + テスト。
4. 採否を結果メモ（スパイクレポート）へ記録し、採用なら本実装 PBI を別途起票。

### 落とし穴
- allocator の再利用により「ランタイムがすでにページを再利用している」場合、改善が見えないことがある。ページフォールト数と peak RSS で判断する。
- 並列ワーカーごとの TLS プールはワーカー数 x プレーンサイズで RSS が増える可能性がある。
- テストでグローバル状態を共有すると並列テストが不安定になるため、テストはスレッドローカルか関数ローカルに閉じる。

## Definition of Done

- [ ] ベースラインと試作の定量比較表（単発/連続、wall/RSS/page faults/instructions）
- [ ] 採否判定と理由、安全性レビュー（unsafe の有無と根拠）
- [ ] 採用の場合：bit 一致・全 CI クリーンで本実装へ。不採用の場合：試作コードを戻し記録を残す
- [ ] 台帳更新
