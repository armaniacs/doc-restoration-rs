# PBI-56 結果メモ: 複数フィクスチャの golden SHA-256 パリティ回帰テスト

- 実施日: 2027-01-03
- 状態: DONE（実装・検証完了）
- 関連: [PBI-56 PBI](2027-01-03-56-backlog-golden-parity-matrix.md)

## 実装内容

- `crates/doc-restoration/tests/parity_golden.rs` を新規追加。公開 API `Restorer::restore_image` を使い、決定論的に生成した 2 サイズのテスト文書画像に対して Classical 1x/2x の出力 RGB を SHA-256 化し、固定 golden と比較する統合テストを追加した。
- テストは 3 件:
  - `bdd_classical_1x_golden_sha256_is_stable`: 1x の全フィクスチャを threads=0 と threads=1 の両方で実行し、golden 一致と両者の一致（ハッシュおよび画素列）を検証。
  - `bdd_classical_2x_threads_parallel_and_sequential_match_golden`: 2x について同様に検証。
  - `bdd_tampered_golden_value_fails_with_fixture_size_expected_and_actual`: golden を 1 文字改変した表で実際に restore を実行し、不一致メッセージが fixture 名・サイズ・スケール・期待値・実測値を含むことを検証。
- 不一致収集は複数ケースをまとめて報告する。メッセージ形式:
  `golden SHA-256 mismatch: fixture='<name>' size=<w>x<h> scale=<1x|2x> threads=<n> expected=<sha> actual=<sha>`

## フィクスチャ仕様

すべてメモリ上で `image::RgbImage` に有界な整数演算で生成し、全画素を初期化する。乱数は固定 seed の xorshift64（shift 13/7/17）。

| fixture | size | seed | 特徴 |
|---|---|---|---|
| `small_160x120` | 160x120 | `0x9E3779B97F4A7C15` | 行並列しきい値（65,536 要素）未満の小サイズ |
| `page_384x256` | 384x256 (98,304 画素) | `0xD1B54A32D192ED03` | 行並列しきい値以上のサイズ |

各フィクスチャは以下を含む:
- 紙色 `RGB(236, 234, 228)` を基準に、約 1/29 の画素を 4..=10 だけ暗くした紙スペックル
- 上半分に 4 行の文字様ストローク（縦棒 2px + 横棒、濃さは行ごとに 52, 61, 70, 79）
- 左下に線画フレーム（矩形枠）と対角線
- 中下に 2px チェッカーの網掛けパッチ（128 と 208 のグレー）
- 右下に飽和カラーパッチ（R 158..213、G 52..111、B 44..83 のグラデーション）

固定リクエスト設定:
- `ScaleMode::X1` / `ScaleMode::X2`
- `RestorationMethod::Classical(ClassicalConfig::default())`
- `RegionPolicy::TextPrioritized(TextRegionConfig::default())`
- `BackgroundPolicy::WhitenPaper`
- `RestorerConfig`: `threads = 0` と `threads = 1` の 2 系統。他フィールドは既定値。

## Golden 値（2027-01-02 ラウンド変更後、PR #43 マージ後 main 79b1753）

threads=0 と threads=1 の出力は全ケースで一致した。

| fixture | size | scale | threads=0/1 共通 SHA-256 |
|---|---|---|---|
| `small_160x120` | 160x120 | 1x | `6e750d9cbd909ef5178d9790ec713eabccf2687328f10c6d6899c8d97e57bd26` |
| `page_384x256` | 384x256 | 1x | `f899773058edf42e357ece0214a77df2d64c78fd09f1bde635a08eef4477dc1a` |
| `small_160x120` | 160x120 | 2x | `b5846d08c4098616c1f58dd27ca6bef7eef880b3fd5ec769c926c4ab50ef025d` |
| `page_384x256` | 384x256 | 2x | `34096d92d023d814a840002cf07a39e663ad44805c088a599e0623f963c72440` |

## 導入前実装との一致

- 2027-01-02 ラウンド 3 の変更前コミット `202b1be`（`79b1753^1`）を一時 git worktree にチェックアウトし、同じ `parity_golden.rs` をコピーして `RUSTC_WRAPPER="" cargo test -p doc-restoration --test parity_golden` を実行した。
- 結果: 3 passed（0.24s）。上記 4 つの golden 値は変更前後で同一だった。
- 既存の `docs/eval/2027-01-02-classical-perf-round3.md` にある A4 1240x1754 / 800x600 の `bench_a4 --hash` 値は別フィクスチャの記録であり、本テストのフィクスチャ golden とは独立。本 PBI では新規フィクスチャの golden を固定し、既存 eval 記録は維持する。

## 負の証明

- `small_160x120` 1x golden の末尾 1 文字を `6` から `7` に改変して `RUSTC_WRAPPER="" cargo test -p doc-restoration --test parity_golden` を実行した。
- 結果: `test result: FAILED. 2 passed; 1 failed; 0 ignored`。失敗メッセージに `fixture='small_160x120' size=160x120 scale=1x threads=0 expected=...bd27 actual=...bd26`（threads=1 も同様）が表示された。
- 改変を元の `6` に戻し、再実行で 3 passed を確認した。

## 実行時間

- 計測環境: Apple M1（8 論理コア）、macOS arm64、ワークスペース dev profile `opt-level = 2`。
- `cargo test -p doc-restoration --test parity_golden`: 3 passed、テスト実行時間 0.24s（ビルド込みのコマンド全体でも約 3.3s）。
- `cargo test --workspace`: 124 passed（10 suites、4.63s）。
- `cargo test -p doc-restoration --features profile`: 88 passed（5 suites、2.04s）。

## Golden 更新手順

1. 出力仕様の意図的な変更でない限り golden は更新しない（不一致はまず回帰として調査する）。
2. 意図的な変更の場合は `cargo test -p doc-restoration --test parity_golden` を実行し、失敗メッセージに出る `actual` の 4 値を `GOLDEN` 表へ反映する。
3. フィクスチャ生成関数・リクエスト設定・golden 表は同期を保ち、フィクスチャを変えた場合は全 golden を再取得して理由を記録する。
4. PR 本文に対象コミット、出力差分の理由、更新した golden 値を明記する。
5. 関連ドキュメント（`docs/eval/2027-01-02-classical-perf-round3.md` など）への参照更新は同じ PR で行う。

## 検証

- `RUSTC_WRAPPER="" cargo fmt --all -- --check`: pass
- `RUSTC_WRAPPER="" cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `RUSTC_WRAPPER="" cargo test --workspace`: 124 passed（10 suites）
- `RUSTC_WRAPPER="" cargo test -p doc-restoration --features profile`: 88 passed（5 suites）
- `RUSTC_WRAPPER="" cargo test -p doc-restoration --test parity_golden`: 3 passed
- `make ci`: pass（後述の最終確認結果を反映）
- `python3 scripts/check-docs-charset.py`: pass

## 補足

- PBI 実装手順にある `docs/eval/2027-01-02-classical-perf-round3.md` へのテスト参照追記は、本ワーカーの所有ファイル外のため未実施。coordinator が同期する。
- 依存追加なし（`sha2` は既存 dependency を使用）。
