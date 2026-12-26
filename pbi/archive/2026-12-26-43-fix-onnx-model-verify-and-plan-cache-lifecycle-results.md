# PBI-43 結果メモ: ONNX モデル検証とプランキャッシュのライフサイクル分離

- 実施日: 2026-12-26
- 状態: DONE
- ブランチ / PR: `fix/onnx-model-verify-and-plan-cache-lifecycle`

## 変更内容

- **検証済みモデル資産の分離**: `onnx.rs` に `VerifiedModel`（SHA-256、`Arc<Vec<u8>>`、tile_size、scale）と `ModelResolver`（セッション内キャッシュ）を追加した。`Restorer` は `models: ModelResolver` と `plans: PlanCache` を分けて保持する。
- **モデル解決の 1 回化とセッション固定**: `ModelResolver::resolve` はキャッシュ有効時にロック内で参照確認し、初回のみ読み込み・SHA-256 検証を行う。検証済みバイト列はセッション中固定され、元ファイルが差し替えられても同じ `Restorer` では再利用する。新しい `Restorer` は再読み込み・再検証する。
- **`ModelSource` の拡張**:
  - `ModelSource::Bytes` を `Arc<Vec<u8>>` に変更し、検証時に `Vec<u8>` を clone せず参照共有した（`ModelSpec::from_bytes(Vec<u8>, ...)` の署名は維持）。
  - `ModelSource::VerifiedBytes { bytes: Arc<Vec<u8>>, sha256: String }` を追加し、マニフェスト検証済みバイト列を再読込・再ハッシュせず扱えるようにした。`ModelSpec::validate` は空バイト列や SHA 形式・期待値一致を検証する。
- **マニフェストの再利用経路**: `ModelEntry::to_model_spec_in_dir` と `to_model_spec_from_bytes` は検証後に `ModelSource::VerifiedBytes` を返すようにした（既存の検証・エラー種別・戻り型 `ModelSpec` は維持）。
- **プランキャッシュの単一フライト化**: `PlanCache` は `PlanKey`（sha256、tile_size、scale）ごとに `OnceLock<Result<Arc<TractPlan>, String>>` のスロットを持ち、`prepare` が `OnnxExecution`（plan + overlap）を返す。並列・冷キャッシュ時も `build_plan` は 1 回だけで、構築失敗は待機側へ共有される。`use_plan_cache=false` は従来どおり毎回構築する。
- **Restorer の利用経路**: `restore_image` はフォールバック判定より前に `resolve` と `prepare` を 1 回ずつ行い、推論時は `OnnxExecution::run_tiled` を使う（事前検証と推論で再取得しない）。`warmup` も同じ経路を使う。
- **CLI 共有層**: `restore_file` は 1 つの `Restorer` を全ページで再利用しており、新しいセッションキャッシュによりモデル解決・プラン構築は最初のページのみとなる（既存ループのままで要件を満たす）。
- **ドキュメント**: README と `docs/pdfukei-integration.md` に「初回解決時に 1 回検証・セッション固定、プランはキーごとに単一フライト、マニフェスト検証済みバイト列は再ハッシュしない」仕様を追記した。CHANGELOG の Changed / Breaking Changes を更新した。
- **計測フック**: `#[cfg(test)]` のモデル読込回数・プラン構築回数カウンタを追加した（本番 API には露出しない）。

## テスト

追加・更新した自動テスト（`crates/doc-restoration/src/onnx.rs`）:

- 既存の `sha256_verification_accepts_match_and_rejects_mismatch` / `missing_path_and_directory_model_resolution_fail_explicitly` を `Arc<Vec<u8>>` 戻り値へ追随
- `tract_runs_1x_and_2x_models_checks_scale_and_caches_plan`: `ModelResolver` + `PlanCache::prepare` + `OnnxExecution` 経路へ更新し、同一プランの再利用と倍率不一致エラーを確認
- `bdd_restorer_reuses_verified_model_and_builds_plan_once_across_pages`: 2 ページ復元でモデル読込 1 回・プラン構築 1 回・出力一致
- `bdd_plan_cache_single_flight_builds_once_under_concurrency`: 4 スレッドが barrier 同期で同一キーを同時要求しても `build_plan` 1 回
- `bdd_plan_cache_shares_build_errors_across_waiters`: 不正 ONNX の構築失敗が待機側にも `ModelLoadError` として共有され、構築は 1 回
- `bdd_model_session_pins_verified_bytes_after_file_change`: 初回解決後にファイルを改ざんしても同一 `Restorer` は固定バイト列で成功し、新規 `Restorer` は失敗
- `bdd_manifest_verified_model_is_not_reread_or_rehashed_by_restorer`: マニフェスト検証済みモデルで復元時、モデル読込回数 0・プラン構築 1 回

実行結果:

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo clippy -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass（88 tests / 9 suites）
- `cargo test -p doc-restoration --no-default-features`: pass（47 tests / 4 suites）
- `cargo test --doc`: pass
- `node --check gui/dist/app.js`: pass
- `make ci`: pass（248 tests、skipped=72）

## 仕様変更・注意点

- `ModelSource::Bytes` の内部型が `Vec<u8>` から `Arc<Vec<u8>>` になり、`ModelSource::VerifiedBytes` が追加された。`ModelSpec::from_bytes(Vec<u8>, ScaleMode)` の呼び出し方は変わらない。
- `ModelManifest::to_model_spec_in_dir` は `ModelSource::Path` ではなく `ModelSource::VerifiedBytes` を返す（検証済みバイト列を保持するため）。マニフェストの検証結果・エラー種別・`ModelSpec` の他フィールドは維持している。
- セッション固定は意図した仕様変更: 同一 `Restorer` でのファイル差し替えは次回解決まで反映されない。新しいファイルを再検証するには新しい `Restorer` を作る。
- `ModelResolver` は同一モデルの同時初回解決をロック内で直列化し、`PlanCache` は `PlanKey` ごとに `OnceLock` で単一フライト化している。構築失敗は `ModelLoadError` として待機側へ共有される。
