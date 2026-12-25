# 外部文献・ライセンス調査レポート（権利クリーンな日本語文書復元・超解像／純 Rust 実装）

- 作成日: 2026-12-20
- 対象 PBI: [PBI-28](../../pbi/archive/2026-12-20-28-backlog-external-literature-license-survey.md)
- 関連: [調査メモ](./日本語文字超解像とRust実装調査.md) / [研究計画書](../superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- 調査範囲: A〜G（論文裏取り、Text/Stroke Prior、劣化モデル、データ・フォント、OCR 評価、Rust 推論基盤、軽量文書復元）
- **全 URL の取得日: 2026-12-20**（以下、特に断りがない限り取得日は全て 2026-12-20）
- 制約遵守: 学習済み重み・データのダウンロードおよび実行は行っていない。個人情報・実務 PDF は扱っていない。
- 注意: ライセンスの記述は公開ライセンス文書・公式 README の整理であり、法的助言ではない。ライセンスが不明なものは「不明」とし、採用可否を断定しない。

### 検証区分の定義

| 区分 | 意味 |
|---|---|
| **検証済み** | 一次情報（論文 HTML/PDF、公式 GitHub の LICENSE/README/ソース、crates.io/Cargo.toml、公式ライセンス文書）を直接取得して確認 |
| **二次情報のみ** | ブログ・issue・ベンダー発表・抄録のみ、または検索スニペット経由でのみ確認 |
| **未確認** | 調査したが一次情報を確認できなかった |
| **存在未確認** | 探索した範囲で文献・リポジトリ・配布物・数値の存在を確認できなかった（不存在の証明ではない） |

---

## 0. エグゼクティブサマリ

### 0.1 調査メモの主要な訂正・注意点

| # | 調査メモの記述 | 一次情報で確認した内容 | 検証区分 | 出典 |
|---:|---|---|---|---|
| 1 | DualTSR は「Real-CE ×4 で DiffTSR 比 ACC +12.78pt」 | **+12.78pt は合成 CTR-TSR ×4**（44.87%→57.65%、TransOCR、Table 1）。RealCE ×4 は 58.00%→62.20% の **+4.20pt**（Table 2）。1.23B→203M、13.3s→132ms は Table 3（A100、batch 1、128×512 出力）と一致 | 検証済み | A1, A2 |
| 2 | DualTSR の引用が 2603.14207 と 2608.04525 の 2 件 | 両方実在するが、**別 arXiv ID・別タイトル・各 v1 のみ**。同一著者 6 名・同一手法・Table 1/2 の数値は一致。効率数値（203M/132ms 等）は 2608v1 のみ。両者の関係を明記した公式文書は未確認 | 検証済み | A1, A2 |
| 3 | DiffTSR は「1.23B パラメータ・×4 推論 13.3 秒」 | **DiffTSR 原典 PDF に該当記載なし**。数値は DualTSR 2608v1 Table 3 の計測（1,231M、13,316ms、A100・batch 1・128×512、200×3 NFE）。TOLA Table 3 では DiffTSR は 874.02M（復元モジュールのみ）・9.9548s（RTX PRO 6000） | 検証済み | A2, A3, A7 |
| 4 | TOLA は PSNR +4.2137dB、FID −12.2271、9.9548s→0.1319s（75.5×） | 原典 v2 Table 1/3 と一致（CTR-TSR-Test ×4、8,089 画像、RTX PRO 6000、100 固定 CTR 画像、batch 1）。v1 は RealCE-200、v2 は RealCE-1K | 検証済み | A3 |
| 5 | DocPristine は PSNR +3.42dB、SSIM +0.0603、parser 78.61→83.66 | 原典 Table 2（DocACE-Real、120 ページ）と一致。コード・重み・DocACE-Synthetic は未公開、GitHub に LICENSE なし。DocACE-Real は非商用学術研究のみ・申請制 | 検証済み | A4 |
| 6 | StyleSRN は「SSIM を維持しつつ認識精度を改善」 | 損失 `L2 + αL_TP + βL_style`（α=0.5, β=1.0）、CRNN 5 特徴マップの Gram MSE は一致。平均 PSNR 21.82 / SSIM **0.7778** で、TATT の SSIM 0.7930 より低い | 検証済み | A5 |
| 7 | TTPSR はタイトル「TTPSR」の論文 | 正式タイトルは *Leveraging text semantics for enhanced scene text image super-resolution*（Intelligent and Converged Networks 2025, 6(2):141–150）。abstract に "two-stage text prior super-resolution (TTPSR) framework" と明記。論文ライセンスは **CC BY-NC-ND 3.0 IGO** | 検証済み | A6 |
| 8 | TADiSR の題名は "Text-Aware Real-World Image Super-Resolution via Diffusion Model" | 正しくは **"...via Diffusion Model with Joint Segmentation Decoders"**（arXiv:2506.04641v1）。TADiSR・FTSR 提案論文で他論文の混同なし。FTSR データは配布未確認 | 検証済み | A8 |
| 9 | DocRes の学習データに DocLayNet を含む（調査メモには記載なし、PBI 検討時の誤認防止） | 論文・コードの学習データは Doc3D / FSDSRD / RDD / Doc3DShade / RealDAE / TDD / (H-)DIBCO 群 / Noisy Office / Synchromedia / PHI / Bickley Diary。**DocLayNet の記載なし** | 検証済み | A10 |
| 10 | Real-ESRGAN 二次劣化の「σ=1–30/1–25」 | これは**ノイズ σ**。blur σ は `[0.2, 3]` / `[0.2, 1.5]`（arXiv v2 Sec. 4.1）。調査メモのその他の確率・範囲は原典と一致 | 検証済み | C1 |
| 11 | sinc は文字・線のリンギング抑制に有効（アブレーション） | 原典 Sec. 4.3 に「特に **text and lines** の周囲で ringing/overshoot を増幅」と明記。ただし根拠は **Fig. 8 (Bottom) の定性図のみ**で、定量表・OCR CER はなし。BSRGAN に sinc はない | 検証済み | C1, C2 |
| 12 | Text Gestalt は TPGSR 併用で 51.8%→52.9% | 51.8→52.9 は **TPGSR + SFM** の値（TextZoom CRNN 平均）。Text Gestalt 単体は TSRN 41.4→48.9。SFM は学習時のみで推論コスト増なしだが、認識器の注意マップを使う | 検証済み | B2 |
| 13 | TPGSR / TATT の補助損失は推論コストを増やさない | **誤り（一部）**。TPGSR は多段（既定 3 段）で TP Module を段ごとに実行し、N=1 でも FLOPs 0.91G→1.72G。TATT も TP Interpreter（global attention）を推論経路に持つ。**学習時のみで推論コスト不変なのは Text Gestalt の SFM / TATT の TSC 損失など** | 検証済み | B1, B2, B3 |
| 14 | Noto Sans JP / BIZ は OFL 1.1、IPAex もオープンフォント | Noto Sans JP / Noto Serif JP / BIZ UDPGothic / BIZ UDPMincho は OFL 1.1。**IPAex は OFL ではなく IPA フォントライセンス v1.0**。Noto Sans JP の Google Fonts 版 OFL.txt には `Reserved Font Name 'Source'` あり | 検証済み | D3〜D6 |
| 15 | NDL OCR / YomiToku を評価器候補にできる | NDLOCR-Lite は CC BY 4.0＋**DINOv3 License**（同梱モデル使用時）。**YomiToku はコード・重みとも CC BY-NC-SA 4.0、さらに競合 OCR/文書解析モデルの開発・学習・評価・ベンチマークを非営利でも禁止** | 検証済み | D1, E1, E2 |
| 16 | Zenn 記事の数値（NDLOCR-lite CER 40.22% 等） | acompany 記事は XFUND ja・M2 CPU の**二次情報**として数値一致。piment 記事には現在シナリオ別 CER が存在せず、メモの数値は **ocrjp.com 記事と一致**（帰属の混在）。NDLOCR-Lite 公式値は CER ではなく文字 F 値と JaWildText 手書き CER | 検証済み / 二次情報のみ | E1, E5 |
| 17 | tract は純 Rust の自己完結推論 | tract-onnx 0.23.11 は実在（最新 0.23.12）。ただし依存の `tract-linalg` がビルド時に **`cc` で SIMD カーネル（`.S`/`.c`）をコンパイル**する。C++ や ONNX Runtime は不要だが「C ツールチェーン完全不要の純 Rust」ではない。rten は純 Rust だが **GroupNorm 非対応** | 検証済み | F1, F2 |
| 18 | 軽量文書復元は 1〜5M の実績がある | 1〜5M・同一解像度・文書特化の end-to-end モデルは**存在未確認**。SauvolaNet（40K・二値化）、DocDiff HRR 単体（4.17M・部品）、NAFNet-C16（2.68–4.35M・自然画像 RSBlur）が該当範囲。文書モデルは DocRes 15.2M、DocDiff 8.20M。CPU 数秒/頁の一次報告も存在未確認 | 検証済み / 存在未確認 | G1〜G4 |

### 0.2 本レポートの使い方

- 「採用可否」は、**コード／重み／学習データ／論文本体**を分けて判断する。コードが MIT でも重みのライセンスが不明な場合は、重みを採用しない。
- 「不明」はライセンス上の条件が確認できていない状態を示す。不明な資産について「商用可」「採用可」と断定しない。
- 外部実データ・外部の事前学習済み OCR 重みは、本プロジェクトの原則（研究計画書 §5・AGENTS.md 制約 2）により、ライセンスが許容的でも**学習・評価データには組み込まない**（参考扱い）。

---

## A. 調査メモ記載論文の裏取り

### A.1 書誌・ライセンス一覧

| ID | 文献・書誌 | 論文ライセンス | コード | 重み | 学習データ | 検証区分 |
|---|---|---|---|---|---|---|
| A1 | **DualTSR** (2603v1) *DualTSR: Unified Dual-Diffusion Transformer for Scene Text Image Super-Resolution*、arXiv:2603.14207v1、2026-03-15、CC BY 4.0 | CC BY 4.0 | 公式コード未公開（「will be released」のみ） | 未公開 | 未公開 | 検証済み（書誌・数値）／コード等は存在未確認 |
| A2 | **DualTSR** (2608v1) *Coupled Continuous–Discrete Generation for Scene Text Image Super-Resolution*、arXiv:2608.04525v1、2026-08-05、CC BY 4.0。A1 と同一著者 6 名・同一 Table 1/2 数値。2608v1 のみ Table 3（効率）を追加 | CC BY 4.0 | 公式コード未公開。非公式再現 `yqwu905/DualTSR_Repro` は LICENSE なし | 未公開 | CTR-TSR 再構築（学習 64,139 / テスト 8,690）。RealCE は aligned subset | 検証済み |
| A3 | **TOLA** *TOLA: Text-Aware One-Step Latent Adaptation for Diffusion-Based Text Image Super-Resolution*、arXiv:2609.29240、v1 2026-09-24 / v2 2026-12-14 | arXiv perpetual non-exclusive 1.0 | GitHub `wei2yun/TOLA`、**MIT**（commit `6f62152…`） | TOLA 学習済み重みの配布リンクは未確認。DiffTSR / TransOCR のベース重みを別途配置 | CTR を利用者側で取得（同梱なし） | 検証済み（コード・数値）／重みは存在未確認 |
| A4 | **DocPristine** *DocPristine: Content-Aware Document Appearance Enhancement under Real-World Mixed Degradations*、arXiv:2611.32176v1、2026-11-24 | arXiv non-exclusive 1.0 | `zihanHuang416/DocPristine`（README と画像のみ、commit `6261f42…`）。**LICENSE ファイルなし** | 未公開 | DocACE-Real（120 ページ、**非商用学術研究のみ・申請制**）。DocACE-Synthetic は配布未確認 | 検証済み／コード・重み・合成データは存在未確認 |
| A5 | **StyleSRN** *StyleSRN: Scene Text Image Super-Resolution with Text Style Embedding*、ICCV 2025（CVF Open Access。著者 README の BibTeX は pp.18693–18702、PDF 上は 18693 以降を確認） | CVF Open Access（著者著作権） | `Yuanssr/StyleSRN`、**Apache-2.0**（commit `ecd7dc7…`）。推論・テストコード | Baidu pan 配布。**個別ライセンス表記なし（不明）** | TextZoom（ライセンス未確認） | 検証済み（コード・論文本体）／重みは不明 |
| A6 | **TTPSR** *Leveraging text semantics for enhanced scene text image super-resolution*、Intelligent and Converged Networks 2025, 6(2):141–150、DOI 10.23919/ICN.2025.0009、online 2025-04-15 | **CC BY-NC-ND 3.0 IGO**（非商用・改変禁止） | 公式リポジトリなし | なし | TextZoom、SVT、ICDAR2013 | 検証済み／コード・重みは存在未確認 |
| A7 | **DiffTSR** *Diffusion-based Blind Text Image Super-Resolution*、CVPR 2024 | CVF Open Access | `YuzheZhang-1999/DiffTSR`、**Apache-2.0**（commit `f983963…`） | Google Drive/Baidu。**個別ライセンス条項なし（不明）** | CTR-TSR-Train（63,644 枚、CTR 由来）。CTR データの再配布リンクなし | 検証済み（コード・学習データ）／重みは不明 |
| A8 | **TADiSR** *Text-Aware Real-World Image Super-Resolution via Diffusion Model with Joint Segmentation Decoders*、arXiv:2506.04641v1、2025-06-05 | arXiv non-exclusive 1.0 | `mingcv/TADiSR`、**MIT**（commit `9d910f8…`） | HF `huqiming513/TADiSR-Models`、`license: other`＝**研究利用のみ**、ベースモデル（Kolors 等）の商用条件に従う | FTSR 50,000 トリプレット（45k 学習/5k テスト）の配布は未確認。Real-CE 学習 337 / テスト 189 ペアを使用（非商用） | 検証済み |
| A9 | **MARCONet** *Learning Generative Structure Prior for Blind Text Image Super-resolution*、CVPR 2023／**MARCONet++** *Enhanced Generative Structure Prior for Chinese Text Image Super-resolution*、arXiv:2508.07537v1、2025-08-11（comments "TPAMI"） | CVF Open Access／arXiv non-exclusive 1.0 | 両者とも GitHub（commit `9160e11…` / `29e40de…`）、**S-Lab License 1.0（非商用のみ、商用は要連絡）** | 両者とも release で重み配布。S-Lab License 1.0 に従う | **合成のみ**（中国語コーパス＋182 フォントファミリ、背景 DIV2K/Flickr2K）。実画像は評価用。**182 フォントの個別ライセンスは不明** | 検証済み |
| A10 | **DocRes** *DocRes: A Generalist Model Toward Unifying Document Image Restoration Tasks*、arXiv:2405.04408v1、2024-05-07、CVPR 2024 | CC BY 4.0 | `ZZZHANG-jx/DocRes`、**MIT**（commit `d3e3a18…`） | OneDrive 配布（`docres.pkl` 等）。**個別ライセンスなし（不明）** | Doc3D / FSDSRD / RDD / Doc3DShade / RealDAE / TDD / (H-)DIBCO 群 / Noisy Office / Synchromedia / PHI / Bickley Diary。**DocLayNet は不使用** | 検証済み |

> 共通の補足: 論文ライセンス（CC BY / arXiv non-exclusive / CVF）は**論文本体**に適用されるもので、コード・重み・データのライセンスを自動的に決めない。TOLA の AAAI 2027 表記は著者リポジトリ README/BibTeX のみで、採択通知は未確認（二次情報のみ）。DualTSR 以外の関連で、調査メモが引用した StyleSRN の OpenReview/arXiv 版は未確認。

### A.2 主要数値とメモとの差分（原典の表・設定つき）

| 文献 | 設定・データセット | 主要数値（原典） | メモとの差分 | 検証区分 | 出典 |
|---|---|---|---|---|---|
| DualTSR | 合成 **CTR-TSR ×4**、Table 1 | ACC 44.87%→57.65%（**+12.78pt**、TransOCR）、NED 63.20%→76.64%、FID 22.24→16.42、LPIPS 0.3952→0.3292、PSNR 20.62→20.54 | +12.78pt は CTR-TSR の値。メモは RealCE と誤記 | 検証済み | A2 |
| DualTSR | **RealCE ×4**（aligned subset）、Table 2 | ACC 58.00%→62.20%（**+4.20pt**）、PSNR 18.09→18.85 | メモに RealCE の数値なし | 検証済み | A2 |
| DualTSR | 効率、Table 3（A100、batch 1、128×512 出力） | DiffTSR 1,231M / 200×3 NFE / 13,316ms / 5.4GB → DualTSR 203M / 4 NFE / 132ms / 1.2GB（100.9×高速） | 数値は一致。帰属は DualTSR 側の計測 | 検証済み | A2 |
| TOLA | CTR-TSR-Test ×4、8,089 画像、Table 1 | PSNR 20.5958→24.8095（**+4.2137dB**）、FID 24.9120→12.6849（**−12.2271**）、TransOCR ACC 0.4645→0.5401、PaddleOCR ACC 0.3970→0.4626 / NED 0.5873→0.6585 | 一致 | 検証済み | A3 |
| TOLA | 効率、Table 3（RTX PRO 6000、100 固定 CTR 画像、batch 1） | 9.9548s→0.1319s（**75.5×**）、MACs 59,213.970G→297.497G、復元モジュール 874.02M→876.23M（学習対象 +2.46M） | 一致 | 検証済み | A3 |
| TOLA | RealCE-1K（v2 Table 2、1,000 real pairs / 192 sources） | PSNR 18.1903→20.6314、SSIM 0.6557→0.6717 | メモに記載なし | 検証済み | A3 |
| DocPristine | DocACE-Real、Table 2（120 ページ、手作業復元 GT） | PSNR 18.44（DocRes）→21.86（**+3.42dB**）、SSIM 0.8537→0.9140（**+0.0603**）、OCR_Overall 78.61（劣化入力）→83.66（DocRes 82.60） | 一致。モデルは Restormer＋凍結 Encoder（MonkeyOCRv2-B 等） | 検証済み | A4 |
| StyleSRN | TextZoom、Table 6/7 | 平均 PSNR 21.82 / SSIM 0.7778、認識精度 CRNN 57.4% / MORAN 64.1% / ASTER 67.3%。損失 `L2 + 0.5 L_TP + 1.0 L_style`、CRNN 特徴 5 枚の Gram 行列 MSE | 「SSIM を維持」は過大。TATT の SSIM 0.7930 より低い | 検証済み | A5 |
| TTPSR | TextZoom、Table 3/4 | 平均 PSNR 21.61 / SSIM 0.7942、ACC ASTER 64.21 / MORAN 60.94 / CRNN 53.49。損失 `α1 L_TP + α2 L_TSC + L_SR`（α1=1, α2=0.1）、NGSR→TP→GSR の 2 段 | 一致 | 検証済み | A6 |
| DiffTSR | CTR-TSR-Test 8,089 枚、RealCE 1,531 ペア、×2/×4、TransOCR 評価 | 原典に 1.23B / 13.3s の記載なし。1.23B / 13.3s は DualTSR Table 3 の値 | 帰属を明確化 | 検証済み | A7, A2 |
| TADiSR | FTSR-TE ×4、Real-CE-val (Aligned) ×4、Table 1 | FTSR-TE: PSNR 25.49 / SSIM 0.736 / LPIPS 0.152 / FID 32.13 / OCR-A 0.662。Real-CE-val: 24.02 / 0.829 / 0.100 / 38.01 / 0.882 | 題名の末尾がメモで欠落 | 検証済み | A8 |
| MARCONet / ++ | 合成（中国語、182 フォント）、CVPR2023 Table 1 | MARCONet ×4: PSNR 24.04 / SSIM 0.873 / LPIPS 0.096 / ACC 92.53。×2: 28.32 / 0.941 / 0.033 / 99.16。コードブック M=6,736、各 1×1×512、s∈{32,64}、L1 制約 | 一致 | 検証済み | A9 |
| DocRes | 5 タスク、Table 1（＋補足 Table 2） | RealDAE 24.65dB / 0.9219、DocUNet* 17.60 / 0.7598、TDD 27.35 / 0.9723、DIBCO'18 FM 89.82 / pFM 94.33 / PSNR 19.35。15.2M（G 項） | 一致 | 検証済み | A10, G3 |

### A.3 ライセンス上の要点（A 項）

- **商用・再配布の制約が強い**: MARCONet/++（S-Lab License 1.0、非商用のみ）、RealCE/RealCE-1K（非商用学術研究のみ、再配布禁止）、MARCONet++ の 182 フォント（ライセンス不明）、DocACE-Real（非商用申請制）、TADiSR 重み（研究利用のみ＋ベースモデル条件）、TTPSR 論文（CC BY-NC-ND、派生物・商用不可）。
- **コードは許容的だが重みが不明**: StyleSRN（Apache-2.0 / 重み不明）、DiffTSR（Apache-2.0 / 重み不明）、DocRes（MIT / 重み不明）、TOLA（MIT / TOLA 重み配布未確認）、TADiSR（MIT / 重みは research-only）。
- **未公開**: DualTSR の公式コード・重み・データ、TTPSR のコード・重み、DocPristine のコード・重み・DocACE-Synthetic、TOLA 学習済み重み、FTSR データセット。
- **本プロジェクトへの含意**: これら 9 文献はいずれも**学習済み重みをそのまま採用する対象にはしない**（ライセンス不明・非商用・未公開・外部実データ依存）。コードの許容的なもの（MIT/Apache-2.0）は、実装の参考・再実装の比較対象に留める。DocPristine/TADiSR/TOLA 等の重いモデルは CPU 2〜3 秒/頁・1〜5M の予算外でもある（§G, §H）。

### A.4 出典（A）

| ID | URL | 版／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| A1 | https://arxiv.org/abs/2603.14207 ・ https://arxiv.org/html/2603.14207v1 | v1, 2026-03-15 | 論文 CC BY 4.0 | 検証済み |
| A2 | https://arxiv.org/abs/2608.04525 ・ https://arxiv.org/html/2608.04525v1 | v1, 2026-08-05 | 論文 CC BY 4.0 | 検証済み |
| A3 | https://arxiv.org/abs/2609.29240 ・ https://arxiv.org/html/2609.29240v2 ・ https://github.com/wei2yun/TOLA （commit `6f62152ea78ebd3f2c258397b3fc97ddd456acb8`） | v2, 2026-12-14 | 論文 arXiv non-exclusive 1.0、コード MIT | 検証済み |
| A4 | https://arxiv.org/abs/2611.32176 ・ https://arxiv.org/html/2611.32176v1 ・ https://github.com/zihanHuang416/DocPristine （commit `6261f42b9edb2f0f54ca5750f974162576c2de9b`） ・ https://github.com/SCUT-DLVCLab/DocACE_Real ・ https://huggingface.co/datasets/Zihan-Huang/DocACE_Real | v1, 2026-11-24／DocACE_Real commit `30bc9b0…` / HF revision `a3fdb4e…` | 論文 arXiv non-exclusive 1.0、コード LICENSE なし、DocACE-Real 非商用申請制 | 検証済み |
| A5 | https://openaccess.thecvf.com/content/ICCV2025/papers/Yuan_StyleSRN_Scene_Text_Image_Super-Resolution_with_Text_Style_Embedding_ICCV_2025_paper.pdf ・ https://github.com/Yuanssr/StyleSRN （commit `ecd7dc7bf3437d9c392653c28dda6738ad32fdfa`） | ICCV 2025 | 論文 CVF OA、コード Apache-2.0、重み不明 | 検証済み |
| A6 | https://www.sciopen.com/article/10.23919/ICN.2025.0009 ・ https://www.sciopen.com/local/article_pdf/10.23919/ICN.2025.0009.pdf | 2025, 6(2):141–150 | **CC BY-NC-ND 3.0 IGO** | 検証済み |
| A7 | https://openaccess.thecvf.com/content/CVPR2024/papers/Zhang_Diffusion-based_Blind_Text_Image_Super-Resolution_CVPR_2024_paper.pdf ・ https://github.com/YuzheZhang-1999/DiffTSR （commit `f9839633f5dbcd7cd80ed0a7609edd6ff5d3b5f5`） | CVPR 2024 | 論文 CVF OA、コード Apache-2.0、重み不明 | 検証済み |
| A8 | https://arxiv.org/abs/2506.04641 ・ https://arxiv.org/html/2506.04641v1 ・ https://github.com/mingcv/TADiSR （commit `9d910f8f67224fae2f57e3d63d68396eebc0b671`） ・ https://huggingface.co/huqiming513/TADiSR-Models （revision `7734c05f7e460b08577c5b1e74907d7078ecb7ff`） | v1, 2025-06-05 | 論文 arXiv non-exclusive、コード MIT、重み `other`（研究利用のみ） | 検証済み |
| A9 | https://openaccess.thecvf.com/content/CVPR2023/papers/Li_Learning_Generative_Structure_Prior_for_Blind_Text_Image_Super-Resolution_CVPR_2023_paper.pdf ・ https://arxiv.org/abs/2508.07537 ・ https://github.com/csxmli2016/MARCONet （commit `9160e11e9098c3c5c0ec15ba70105b2165b37e68`） ・ https://github.com/csxmli2016/MARCONetPlusPlus （commit `29e40deeb56650637bb976270fdb2deab4ee0716`） | CVPR 2023／2508v1, 2025-08-11 | 論文 CVF OA / arXiv non-exclusive、コード・重み S-Lab License 1.0（非商用） | 検証済み |
| A10 | https://arxiv.org/abs/2405.04408 ・ https://arxiv.org/html/2405.04408v1 ・ https://github.com/ZZZHANG-jx/DocRes （commit `d3e3a18c7c7ad10e4615ca2eb6a10f83128d8560`） | v1, 2024-05-07 | 論文 CC BY 4.0、コード MIT、重み不明 | 検証済み |
| A11 | https://github.com/mjq11302010044/Real-CE （commit `14b83bed78c64819653c63d76ccd0b46cc3ee5ca`） | 2023 | README: 非商用学術研究のみ・再配布禁止 | 検証済み |

---

## B. 日本語文書に転用可能な Text Prior / Stroke Prior（外部認識器重みなし・学習時のみ損失）

### B.1 主要 3 手法の比較（原典確認）

| 項目 | TPGSR | Text Gestalt | TATT |
|---|---|---|---|
| 原典・版 | arXiv:2106.15368v2（2021-06-30）。コード README は TIP 2023 表記 | arXiv:2112.08171v1（2021-12-13）、AAAI 2022 | arXiv:2203.09388v2（2022-03-18）、CVPR 2022 |
| 損失・係数 | 単段 `L_S + α‖t_H−t_L‖ + βD_KL(t_L‖t_H)`（α=β=1、ε=1e−6）。3 段 `L_mt=Σ λ_i L_i`、**λ1=1/4, λ2=1/4, λ3=1/2**（既定 N=3） | `L_PSM`（L2）＋`λ_SFM L_SFM`（ストロークレベル注意マップの L1）。λ_SFM は 50 が最良 | `L_SR + αL_TP + βL_TSC`。**α=1, β=0.1**。TSC はランダム変形に対する tripled SSIM |
| 認識器・事前学習 | CRNN を SynthText+MJSynth で事前学習→TextZoom で fine-tune。文字集合 37（英数字） | **筆画レベル Transformer を Synth90k+SynthText で自前事前学習**（文字ラベルから筆画列を生成）。凍結し注意マップのみ使用。評価用 CRNN 等は別途 | TP Generator を **crnn.pytorch の学習済み重み**で初期化。文字集合 37 |
| 推論時の TP / 認識器 | **必要**。多段では段ごとに TP Module を実行（TP Module 非共有・SR Module 共有） | **不要**。テスト時は PSM のみ。SFM は学習時のみ | **必要**。TP Interpreter（global cross-attention）が推論経路に残る |
| TextZoom 2× 数値 | TPGSR-TSRN（3 段）CRNN 平均 **51.8%**、ASTER 62.8%、MORAN 60.5%。N=1..5 ablation: 49.8 / 50.9 / 51.8 / 52.6 / 53.1 | TSRN 骨格 CRNN 41.4→**48.9%**。**TPGSR+SFM 51.8→52.9%**（Text Gestalt 単体ではない） | TATT CRNN **52.6%**（easy 62.6 / med 53.4 / hard 39.8）、ASTER 63.6%、MORAN 59.5%、PSNR 21.52、SSIM 0.7930。TSC なし 51.6→52.6% |
| 推論コストの実測 | N=1 で TPGSR-TSRN 1.72G FLOPs（TSRN 5 SRB 0.91G、7 SRB 1.16G）。N=3 の FLOPs は原典に表なし | SFM はテスト時不使用。学習時のみ **+62.0M params / +13.6G FLOPs**（TSRN 本体 2.8M / 0.9G） | 全体 14.9M。論文中の fps 比較（TATT 960 / TPGSR 1,085、TPGSR の段数は明記なし）。論文自身が TP Interpreter の計算量がテキスト長で増えると記載 |
| ライセンス | 論文 arXiv non-exclusive。コード **MIT**（Copyright 2022 MA Jianqi）。SR 重み配布なし。TPG は外部重み | 論文 **CC BY 4.0**。`FudanVI/FudanOCR` は **LICENSE ファイルなし**。重みは Baidu NetDisk 配布、条件記載なし | 論文 arXiv non-exclusive。コード **MIT**。SR 重み配布なし。TPG は external crnn.pytorch 重み |
| 検証区分 | 検証済み | 検証済み | 検証済み |

### B.2 外部 OCR 重みなし・自前学習・学習時のみ損失の先行例

| 手法 | 補助ネット／教師 | 外部 OCR 重み | 推論時コスト | 文字ラベル | 数値（設定） | コード・重み | 検証区分 |
|---|---|---|---|---|---|---|---|
| **Text Gestalt の SFM**（AAAI 2022） | 筆画レベル Transformer 認識器の凍結注意マップ。Synth90k+SynthText で自前学習 | **SFM には不要**（評価用 OCR は外部） | **増なし（学習時のみ）** | 必要（合成文字列→筆画列に変換） | TextZoom TSRN + CRNN avg 41.4→48.9%、Degraded-IC13（手書き漢字）83.4→86.1%、PE92（韓国語）90.74→92.37% | FudanOCR は LICENSE なし、重み条件不明 | 検証済み |
| **Nakaune et al. skeleton-aware text ISR**（BMVC 2021） | 骨格化ネットワーク（TSRN 型）を合成テキスト＋骨格ペアで学習し凍結 loss network に使用。骨格 GT 生成に line-width 正規化ネットを使用 | **OCR 認識器不使用** | 学習時のみの loss network（推論時間の実測記載なし） | 不要（画像ペア＋骨格 GT） | TextZoom ASTER avg 58.2→60.9%（+SA+sk）。loss 0.8·BCE+0.2·(1−Dice)、β=0.008 | 公開コード・重み未確認 | 検証済み（BMVC PDF） |
| **Park, Semantic SR via Self-Distillation**（Electronics 2022） | 画像レベルの semantic loss（VGG-19 特徴、ImageNet 由来の外部重み） | OCR 重み不要（VGG-19 は外部学習済み） | 増なし（SR-CNN のみ） | 不要 | OBCC-OCR 等で PSNR 最大 +0.3dB。OCR 認識精度は未評価 | コード未確認、論文 **CC BY 4.0** | 検証済み（MDPI 本文） |
| **Real-CE edge-aware learning**（ICCV 2023） | 画像・特徴空間の edge 構造監督 | OCR ラベルは評価用 | 学習時のみと読める（要確認） | 評価用 | 中英実シーンで改善。データは非商用研究限定 | データ **非商用学術研究限定**、コードは BasicSR ベースで独立 LICENSE 表示なし | 一部検証 |
| **GlyphSR**（AAAI 2025） | Glyph Extraction に SAM（外部）、TPG に PARSeq 等 | **外部重みあり** | GFM は推論にも入る | 一部必要 | TextZoom CRNN avg 62.1%（二次まとめのみ） | GitHub LICENSE なし、重み Baidu | 二次情報のみ |

### B.3 日本語への転用

- **査読付きの日本語 STISR 研究・日本語 STISR ベンチマークは、今回の探索範囲では存在未確認**（arXiv 検索・Web 検索）。日本語適用として確認できたのは、株式会社 Rosso の技術ブログ（2023-04-07、note。自前 CRNN 4,129 文字・12 フォント、32×320 の横書き文字列、TPGSR＋Text Gestalt SFM の実験、漢字の画数誤りを明記）のみで、**二次情報のみ**（非査読・定量ベンチなし・縦書き未対応）。
- 中国語の適用例: TPGSR の MTWI 中英予備実験（文字認識精度: Bicubic 27.7% / TSRN 41.1% / TPGSR-TSRN 42.7% / HR 56.1%）。Text Gestalt の Degraded-IC13（手書き漢字）と PE92（韓国語）。いずれも横書き文字列クロップで、かな・縦書きは未検証。
- **本プロジェクトへの含意（PBI-30）**: 「外部 OCR 重みなし・合成データで自前学習した小型認識器・学習時のみ補助損失・推論コスト不変」を最も満たす先行例は **Text Gestalt の SFM**（および OCR を使わない Nakaune skeleton loss）。ただし Text Gestalt は英語中心・筆画ラベル必須・コード/重みのライセンスなし。PBI-30 では、コードや重みを流用せず、**自作の小型認識器（合成 train split のみで学習）と学習時限定の損失を自前実装**し、補助損失あり・なしで ONNX の形状・演算子・推論時間が同一であることを検証する設計が妥当。TPGSR/TATT 型の推論時 TP 注入は推論コストが増えるため、CPU 予算の主経路には不向き。

### B.4 出典（B）

| ID | URL | 版／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| B1 | https://arxiv.org/abs/2106.15368 ・ https://arxiv.org/html/2106.15368v2 ・ https://github.com/mjq11302010044/TPGSR （LICENSE.md） | v2, 2021-06-30 | 論文 arXiv non-exclusive、コード MIT（Copyright 2022 MA Jianqi） | 検証済み |
| B2 | https://arxiv.org/abs/2112.08171 ・ https://arxiv.org/html/2112.08171v1 ・ https://github.com/FudanVI/FudanOCR/tree/main/text-gestalt | v1, 2021-12-13 | 論文 CC BY 4.0、コード LICENSE なし、重み条件記載なし | 検証済み |
| B3 | https://arxiv.org/abs/2203.09388 ・ https://arxiv.org/html/2203.09388v2 ・ https://github.com/mjq11302010044/TATT （LICENSE） | v2, 2022-03-18 | 論文 arXiv non-exclusive、コード MIT | 検証済み |
| B4 | https://www.bmva-archive.org.uk/bmvc/2021/assets/papers/1482.pdf | BMVC 2021 | 論文著者著作権・無改変配布可の但し書き。コード未公開 | 検証済み |
| B5 | https://www.mdpi.com/2079-9292/11/14/2137 | Electronics 2022, 11(14), 2137（2022-07-08） | 論文 CC BY 4.0 | 検証済み |
| B6 | https://arxiv.org/abs/2308.03262 ・ https://github.com/mjq11302010044/Real-CE （README） | v1, 2023-08-07 | データ非商用学術研究限定 | 検証済み |
| B7 | https://note.com/rosso_blog/n/nd5dc2eea3134 ・ https://note.com/rosso_blog/n/ned8ef2c6aa8d | 2023-04-07 | 非公開・非査読ブログ | 二次情報のみ |
| B8 | https://github.com/WenjiaWang0312/TextZoom ・ https://github.com/ankush-me/SynthText ・ https://github.com/TriplePool/GlyphSR | — | TextZoom LICENSE なし、SynthText Apache-2.0（背景画像は別）、GlyphSR LICENSE なし | 検証済み |

---

## C. 劣化モデル（Real-ESRGAN 二次劣化・sinc、BSRGAN、文書特化）

### C.1 Real-ESRGAN 二次劣化の仕様（原典 v1/v2 と公式コード）

原典 Sec. 4.1 の数値は v1/v2 で同一。調査メモの主要数値は一致するが、**σ=1–30/1–25 はノイズ σ** であり blur σ ではない。resize 確率・ω_c 等は原典本文ではなくコードにのみ記載。

| パラメータ | 原典（Sec. 4.1） | 公式コード（`realesrgan_dataset.py` / `train_realesrgan_x4plus.yml`） | 検証区分 |
|---|---|---|---|
| 次数 | second-order（Sec. 3.2, 4.1） | 2 process | 検証済み |
| blur 種別確率 | Gaussian / generalized / plateau = **0.7 / 0.15 / 0.15** | 6 細分 `[0.45, 0.25, 0.12, 0.03, 0.12, 0.03]`（家族合計 0.70/0.15/0.15） | 検証済み |
| blur カーネルサイズ | `{7, 9, …, 21}` | 7..21（`2*v+1, v=3..10`） | 検証済み |
| blur σ | **`[0.2, 3]` / 2 段目 `[0.2, 1.5]`** | `blur_sigma: [0.2, 3]`, `blur_sigma2: [0.2, 1.5]` | 検証済み |
| 一般化ガウス / plateau β | generalized `[0.5, 4]`, plateau `[1, 2]` | `betag_range: [0.5, 4]`, `betap_range: [1, 2]` | 検証済み |
| blur 内 sinc | 確率 **0.1** | `sinc_prob: 0.1`, `sinc_prob2: 0.1`。サイズ 7..21、ω_c は size<13 で `[π/3, π]`、size≥13 で `[π/5, π]` | 検証済み（ω_c はコードのみ） |
| 2 段目 blur のスキップ | 0.2 | `second_blur_prob: 0.8`（=スキップ 0.2） | 検証済み |
| ノイズ種別 | Gaussian / Poisson = 0.5 / 0.5 | `gaussian_noise_prob: 0.5` | 検証済み |
| ノイズ σ | **`[1, 30]` / 2 段目 `[1, 25]`** | `noise_range: [1, 30]`, `noise_range2: [1, 25]` | 検証済み |
| Poisson scale | **`[0.05, 3]` / 2 段目 `[0.05, 2.5]`** | 同値 | 検証済み |
| gray noise 確率 | 0.4 | `gray_noise_prob: 0.4` | 検証済み |
| JPEG 品質 | `[30, 95]`（各段） | `jpeg_range: [30, 95]`, `jpeg_range2: [30, 95]` | 検証済み |
| 最終 sinc | 確率 **0.8** | `final_sinc_prob: 0.8`、サイズ 7..21、ω_c `[π/3, π]` | 検証済み（詳細はコードのみ） |
| random resize | 「random resize operation」（本文は詳細なし） | 1 段目 `resize_prob: [0.2, 0.7, 0.1]`（up/down/keep）、`resize_range: [0.15, 1.5]`。2 段目 `[0.3, 0.4, 0.3]`、`[0.3, 1.2]`。補間 area/bilinear/bicubic を一様 | 検証済み（コードのみ） |
| 最終 sinc と JPEG の順序 | ランダム入替（Sec. 3.3） | 50/50 で入替 | 検証済み |
| GT の USM sharpening | Real-ESRGAN+ で使用（Sec. 4.1） | `USMSharp` を GT に適用 | 検証済み |

### C.2 sinc のアブレーション（原典の証拠範囲）

- **原典の記述（検証済み）**: Real-ESRGAN v2 Sec. 4.3（Real-ESRNet）:
  > "If sinc filters are not employed during training, the restored results will amplify the ringing and overshoot artifacts that existed in the input images, as shown in Fig. 8 (Bottom), especially around the text and lines. In contrast, models trained with sinc filters can remove those artifacts."
- 証拠の種類は **Fig. 8 (Bottom) の定性図のみ**。PSNR/SSIM・OCR CER・線幅・リンギング量の定量表は原典にない。Sec. 4.3 の generalized/plateau blur 除去 ablation も「on most samples, their differences are marginal」で定量表なし。
- **BSRGAN に sinc はない**（原典・公式コードとも）。BSRGAN はランダムシャッフル型劣化の先行研究であり、sinc は Real-ESRGAN Sec. 3.3 で導入されたもの。調査メモの「BSRGAN 由来の sinc」という理解は誤り。

### C.3 Real-ESRGAN vs BSRGAN の仕様差

BSRGAN の正しい arXiv は **arXiv:2103.14006**（v1 2021-03-25 / v2 2021-09-30、ICCV 2021）。`2101.10015` は AdderNet ハードウェア論文で別物。

| 観点 | BSRGAN | Real-ESRGAN | 検証区分 |
|---|---|---|---|
| 構成 | 6〜7 操作のランダムシャッフル | 2 段固定パイプライン（blur→resize→noise→JPEG）×2 | 検証済み |
| blur | 等方／異方ガウスのみ。カーネルは論文 7..21、コード 7..25（差分あり） | 等方／異方＋一般化＋plateau。7..21 | 検証済み |
| sinc | なし | blur 内 p=0.1、最終 p=0.8 | 検証済み |
| noise | ガウス（整数 σ 1..25/255。コードは 2/255 下限）、ISP センサーノイズ p=0.25 | ガウス／ポアソン各 0.5、σ `[1,30]/[1,25]`、gray 0.4 | 検証済み |
| JPEG | 2 回（中間 p=0.75、最終 1）、q `[30,95]`。コードは中間 p=0.9（差分） | 各段 1 回、q `[30,95]`、最終 sinc と 50/50 入替 | 検証済み |
| コードライセンス | **Apache-2.0** | **BSD-3-Clause** | 検証済み |
| 重み | Releases/Drive、個別条項なし（不明） | README/model_zoo、個別条項なし（不明） | 検証済み／不明 |

### C.4 文書特化の劣化合成（DocRes / DocDiff / DE-GAN）

- **DocRes**（arXiv:2405.04408）: 独自の汎用劣化合成は持たず、既存の合成・実データセット（Doc3D、FSDSRD、RDD、Doc3DShade、RealDAE、TDD、(H-)DIBCO、Noisy Office 等）を利用。コード MIT、重み個別ライセンス不明、各データセットの条件は個別未確認（[A10]）。
- **DocDiff**（正しい arXiv: **2305.03892**、ACM MM 2023。`2302.12066` は別論文）: 独自合成は**密な透かしと印章のみ**（透かしの不透明度 0.7–0.95、透かし文書 1754×1240、印章 512×512 等）。汎用の blur/JPEG/ノイズ劣化合成は持たない。コード MIT、重み独立条項なし（不明）、背景文書画像は非公開。
- **DE-GAN**（正しい arXiv: **2010.08764**、TPAMI 2022。`2006.15021` は別論文）: 汎用劣化合成なし。透かし合成のみ自前作成。コード **GPL-3.0**、README に「学術研究用途のみ、商用は著者へ連絡」。重み Google Drive。
- 含意: 文献の劣化合成を参照する場合は Real-ESRGAN / BSRGAN のコード（BSD-3 / Apache-2.0）が許容的。DocDiff 等の文書特化論文は劣化モデルの提供元ではない。

### C.5 日本語縦書き・低解像度向けの知見

- **Synth-JDoc**（arXiv:2608.28248v1、2026-08-28）: 日本語の縦書き・横書き・多段組文書を HTML/CSS で合成（17,970 枚）。劣化は走査風（ガウスノイズ、回転・透視、線形影・ビネット、一定確率のブラー）＋ Augraphy（InkBleed、InkMottling、紙色・テクスチャ、汚れ、落書き、影、折り目）。構成はクリーン 40% / 走査風 30% / Augraphy 30%。コード **Apache-2.0**、データ **CC BY 4.0**。VJRODa 評価で Qwen2.5-VL-7B の CER が 154→65.1（+JSSODa）→34.5（+Synth-JDoc）等の改善を報告。ただし劣化種別ごとの ablation・DPI 掃引ではない。
- **NDLOCR / NDLOCR-Lite**: README・文献リストに劣化パラメータの研究は確認できず。
- **低解像度スキャン（DPI）と認識率の関係、縦書き特有の二値化・ぼけ・JPEG 劣化パラメータの体系的知見は、今回の探索範囲では存在未確認**。
- **劣化が OCR CER に与える影響**:
  - IEEE Access 2026 の圧縮 OCR 劣化研究（DOI 10.1109/ACCESS.2026.3724788、**抄録のみ**＝二次情報のみ）: OmniDocBench と DocLayNet の 1,951 ページ、56,579 件のページ×設定、解析可能行の 34.9% で CERΔ>0.02、低 SSIM と高 CERΔ の行レベル Jaccard は 0.053。blur・解像度は扱っていない。
  - arXiv:2609.13815 はガウスブラー σ=5.0 固定条件で PaddleOCR CER 0.42 等を報告するが、劣化強度別の掃引ではない。
  - 日本語文書で blur/JPEG 強度×CER の掃引は**存在未確認**。

### C.6 出典（C）

| ID | URL | 版／コミット／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| C1 | https://arxiv.org/abs/2107.10833 ・ v1/v2 PDF ・ https://github.com/xinntao/Real-ESRGAN （master `a4abfb2`、劣化コード最終コミット `7dd860a`） | v1 2021-07-22 / v2 2021-08-17 | 論文 arXiv non-exclusive、コード BSD-3-Clause、重み不明 | 検証済み |
| C2 | https://arxiv.org/abs/2103.14006 ・ https://github.com/cszn/BSRGAN （main `5ce1a9c`、`utils/utils_blindsr.py`） | v2 2021-09-30 | コード Apache-2.0、重み不明 | 検証済み |
| C3 | https://arxiv.org/abs/2305.03892 ・ https://github.com/Royalvice/DocDiff （main `f422a3a`） ・ https://arxiv.org/abs/2010.08764 ・ https://github.com/dali92002/DE-GAN （master `7281836`） | DocDiff ACM MM 2023、DE-GAN TPAMI 2022 | DocDiff コード MIT、DE-GAN コード GPL-3.0＋README 学術利用限定 | 検証済み |
| C4 | https://arxiv.org/abs/2608.28248 ・ https://github.com/llm-jp/synth-jdoc ・ https://huggingface.co/datasets/llm-jp/Synth-JDoc | v1, 2026-08-28 | コード Apache-2.0、データ CC BY 4.0 | 検証済み |
| C5 | https://doi.org/10.1109/ACCESS.2026.3724788 | IEEE Access vol.14 pp.144402–144419（2026） | CC BY（抄録のみ確認） | 二次情報のみ（抄録） |
| C6 | https://arxiv.org/abs/2609.13815 | 2026-09-12 | 未確認 | 一部検証 |
| C7 | https://github.com/ndl-lab/ndlocr_cli ・ https://github.com/ndl-lab/ndlocr-lite | ver.2.1 / master | CC BY 4.0（NDLOCR-Lite は DINOv3 条件付き） | 検証済み |

---

## D. データ・フォント

### D.1 日本語文書の公開データセット（参考扱い・原則として利用しない）

本プロジェクトは「自前合成のみ・外部実データ不使用」が原則（研究計画書 §5.1、AGENTS.md 制約 2）。以下の公開データセットは、ライセンスが学習利用を許容するものでも**参考情報としてのみ記載し、学習・評価データに組み込まない**。

| データセット（提供元） | ライセンス | 商用／再配布／学習利用 | 本プロジェクトでの扱い | 検証区分 |
|---|---|---|---|---|
| **NDLOCR-Lite**（国立国会図書館）: コード・同梱モデル | README はプログラムを **CC BY 4.0** と明記し、レイアウトモデルのバックボーンに DINOv3 蒸留 ViT-Tiny を使うため **同梱モデル使用時は DINOv3 License も遵守**と記載。DEIMv2 部分は Apache-2.0。モデル単体の独立ライセンス条項は未確認 | 商用可・再配布可・学習利用可（CC BY 4.0 と DINOv3 条項に従う場合） | 参考。任意の評価 OCR 候補。モデルを成果物に同梱・再配布しない | 検証済み（D1, D7） |
| **NDL パブリックドメイン OCR 学習用データセット part1/part2**（NDL） | **PDM（Public Domain Mark 1.0）**、著作権保護期間満了資料 | 商用可・再配布可・学習利用可（自由な二次利用） | 参考のみ。外部実データ不使用のため学習・評価に使わない | 検証済み |
| **NDL-DocL データセット（レイアウト）**（NDL） | **PDM** | 同上 | 参考のみ | 検証済み |
| **OCR 学習用データセット（みんなで翻刻）**（NDL） | **CC BY-SA 4.0** | 商用可・再配布可・学習利用可（表示・継承の条件） | 参考のみ。NDLOCR-Lite の文字認識学習手順が参照。NDLOCR フル版は別途非公開データも使用 | 検証済み |
| **近代雑誌 OCR 学習用データセット**（CODH・国語研） | **CC BY 4.0** | 商用可・再配布可・学習利用可（出典表示） | 参考のみ | 検証済み |
| **日本古典籍くずし字データセット**（CODH・国文研） | **CC BY-SA 4.0** | 商用可・再配布可・学習利用可（表示・継承） | 参考のみ | 検証済み |

補足（検証済み）:
- NDLOCR-Lite の学習手順（`train/README.md`）は文字認識に「OCR 学習用データセット（みんなで翻刻）」の利用方法を案内し、レイアウト認識の学習データ変換は「準備中」。学習済みチェックポイントの個別ライセンスは README 上明記なし（未確認）。
- NDLOCR-Lite 同梱モデルの独立ライセンス条項は未確認。PyPI 版は初回に NDL 配信 URL から ONNX を取得し SHA-256 を検証する。NDL 配信サーバー上のモデルのライセンス表示は確認できず（未確認）。
- NDLOCR（フル版）は公開データに加え、著作権保護期間が存続する資料から作った非公開データでも学習したと README に記載（NDL ラボのスライド内容は二次情報のみ）。本プロジェクトでは使用しない。
- CC BY-SA 4.0 データで学習したモデル重みが「継承（ShareAlike）」の対象になるかはライセンス文面上明らかでなく、**要確認**（ただし本プロジェクトは使用しないため実務影響なし）。
- 新聞特化型の公開 OCR 学習データセットは今回の範囲では存在未確認。

### D.2 フォントライセンス一覧

| フォント | 配布元・確認したライセンス文書 | ライセンス | RFN（Reserved Font Name） | 検証区分 |
|---|---|---|---|---|
| **Noto Sans JP** | Google Fonts `ofl/notosansjp/OFL.txt`。notofonts/noto-cjk の `Sans/LICENSE` は OFL 本文のみ | **OFL 1.1** | Google Fonts 版の著作権行に **`with Reserved Font Name 'Source'`** あり。noto-cjk 版 LICENSE には RFN 記載なし | 検証済み |
| **Noto Serif JP** | Google Fonts `ofl/notoserifjp/OFL.txt` | **OFL 1.1** | なし（確認した OFL.txt の著作権行に RFN 指定なし） | 検証済み |
| **BIZ UDPGothic** | Google Fonts `ofl/bizudgothic/OFL.txt` | **OFL 1.1** | なし | 検証済み |
| **BIZ UDPMincho** | Google Fonts `ofl/bizudpmincho/OFL.txt` | **OFL 1.1** | なし | 検証済み |
| **M PLUS（M+ FONTS、M PLUS 1/2/3 等）** | `coz-m/MPLUS_FONTS` の `OFL.txt`（Copyright 2021 The M+ FONTS Project Authors） | **OFL 1.1** | なし | 検証済み |
| **Source Han Sans / Serif** | `adobe-fonts/source-han-sans` / `source-han-serif` の LICENSE.txt | **OFL 1.1** | **`Source`** | 検証済み |
| **Klee One** | Google Fonts `ofl/kleeone/OFL.txt` | **OFL 1.1** | なし | 検証済み |
| **IPAex Gothic / IPAex Mincho** | 文字情報技術促進協議会（moji.or.jp） | **IPA フォントライセンス v1.0**（OFL ではない）。IPAex Ver.004.01（2019-04-26） | なし（IPA 独自条項） | 検証済み |
| **IPA フォント（IPA 明朝/ゴシック、IPA P 明朝/P ゴシック）** | 同上 | **IPA フォントライセンス v1.0**（Ver.003.03）。Ver.002.03 以前は旧契約で派生フォント再配布不可 | — | 検証済み |

### D.3 OFL / IPA ライセンスの要点と、合成画像・モデル重みへの影響

**OFL 1.1（一次情報の文言・要旨、検証済み）**
- 条件 5: Font Software は改変・未改変を問わず全体として OFL で配布する必要がある。ただし「フォントを使って作成された文書」には OFL を維持する要件を適用しない。
- FAQ 1.1.1 / 1.13: OFL フォントで作ったグラフィックの著作権は作成者にあり、OFL の対象にならない。フォント自体を再配布・同梱・改変するときだけ条件を守る。
- FAQ 1.25（AI が新しい**フォント**を作る場合）: OFL フォントのソースファイルを入力・学習データに含む生成フォントは派生著作物とみなし、OFL のままにする必要がある（別ライセンスにするには権利者の明示許可）。
- FAQ 1.26（AI ベースのデザインツール）: 結果がフォントであることを意図しない限り、OFL フォントの利用は可能。グラフィック出力は通常利用と同様とする。
- RFN: OFL 条件 3 により、改変版フォントの主フォント名に RFN を使う場合は権利者の書面許諾が必要。**未改変のフォントをそのまま使う／画像出力だけを使う限り、RFN の実務影響はない**。配布物に同梱する場合は、実際に取得した配布物に付属する `OFL.txt` をそのまま同梱するのが安全。

**IPA フォントライセンス v1.0（検証済み）**
- 第 2 条 2〜3 項: 印刷物・デジタルコンテンツにおいて、テキストや文字画像としてフォントを使用でき、商用・非商用を問わず複製・利用できる。
- 第 2 条 5 項: デジタルドキュメント内のコンテンツをレンダリングするためだけに埋め込まれたフォントは、ドキュメントの複製・利用に本契約の義務を負わない。
- FAQ 5.2: IPA フォントをテキスト・文字画像として利用することは「IPA フォントの再配布に該当しない」。サーバー側で画像化するテキスト、バナー、CAPTCHA、ロゴ、テロップ等も例示。
- 第 3 条 2 項（未改変再配布）: 名称変更禁止、加工・改変禁止、本契約の写しの添付必須。
- 第 3 条 1 項（派生プログラム再配布）: 追加ファイル・オリジナルに戻す手段の提供、同一ライセンス継承、名称に「IPA」を含めない、一般公開等の厳しい条件。
- FAQ 3.1: ビットマップフォント作成、グリフ抽出によるフォントファイル作成、形式変換は派生プログラムに当たり得る。
- **AI・機械学習に関する明文規定はない**（未確認ではなく「記載なし」を確認）。

**プロジェクトへの整理（法的助言ではない）**

| 対象 | 整理 | 不確実性 |
|---|---|---|
| フォントから生成した合成ページ画像・劣化画像・保護マスク | OFL・IPA のどちらでも、生成画像にフォントのライセンスを継承させる必要はないと解釈できる。**Apache-2.0 / CC BY 4.0 で配布可能** | 通常のラスタライズ利用が前提。グリフ輪郭を抽出してフォント／グリフ集として配布する場合は別扱い |
| 合成データのメタデータ・dataset card | データセット側のライセンスで配布可能。使用フォント名・版・ライセンス・取得元を記録 | 既存テキスト・既存画像を混ぜる場合は別途権利確認 |
| **自前学習したモデル重み** | OFL の `Font Software`／IPA の `Digital Font Program` の定義はフォントプログラム自体を対象とし、画像復元モデルの重みを明文で規律していない。**Apache-2.0 等で別途公開する整理は可能** | **重みがフォントの派生著作物に当たるかは明文なし＝要確認**。フォント生成・グリフ抽出モデルにすると論点が変わる |
| フォントファイルをデータセット／リポジトリに同梱 | フォント部分は Apache-2.0 / CC BY 4.0 にできない。OFL なら OFL、IPA なら IPA のまま、別ディレクトリ・別ライセンスファイルで同梱（IPA は名称変更不可・契約写し添付） | サブセット化・WOFF 変換は OFL では Modified Version、IPA では派生プログラムに当たり得る |
| フォント生成モデル・ビットマップフォント・グリフ集 | OFL FAQ 1.25 / IPA FAQ 3.1 の制約対象になり得る | 本プロジェクトは画像復元モデルであり対象外とする設計を明記するのが安全 |

**D 項の結論**: 合成データ生成には **OFL 1.1 の未改変フォント（BIZ UDPGothic/UDPMincho、Noto Serif JP、Noto Sans JP、M PLUS、Klee One 等）** を SHA-256・ライセンス全文つきで固定するのが最も単純。IPAex は OFL ではないため、使う場合は IPA フォントライセンスの条件（未改変・契約写し添付、派生プログラムの厳格条件）を台帳に別条項として記録する。生成画像・データセットにはフォントライセンスを継承させず、**フォントファイル本体と生成データのライセンスを分離**して管理する。Noto Sans JP の RFN `Source` は未改変使用なら問題にしないが、取得元の OFL.txt をそのまま同梱する。

### D.4 出典（D）

| ID | URL | 版／コミット／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| D1 | https://github.com/ndl-lab/ndlocr-lite （HEAD `339d8e458774f8f63b833135df16ccae500eb04a`） ・ README ・ LICENCE ・ `train/README.md` ・ https://lab.ndl.go.jp/news/2026/2026-11-24 | ver.2.0.0（2026-11-24） | コード・同梱モデル CC BY 4.0、DINOv3 License、DEIMv2 Apache-2.0 | 検証済み |
| D2 | https://github.com/ndl-lab/pdmocrdataset-part1 ・ https://github.com/ndl-lab/pdmocrdataset-part2 ・ https://github.com/ndl-lab/layout-dataset ・ https://github.com/ndl-lab/ndl-minhon-ocrdataset ・ https://codh.rois.ac.jp/modern-magazine/dataset ・ https://codh.rois.ac.jp/char-shape/ | 各 HEAD（part1 `3223b87c…` / part2 `965e44f9…` / layout `39a10dbe…` / minhon `ed131763…`） | PDM / CC BY-SA 4.0 / CC BY 4.0 | 検証済み |
| D3 | https://openfontlicense.org/open-font-license-official-text/ ・ https://openfontlicense.org/documents/OFL-FAQ.txt | OFL 1.1（2007-02-26）、FAQ 1.1-update8（2026-11） | OFL 1.1 | 検証済み |
| D4 | https://raw.githubusercontent.com/google/fonts/main/ofl/notosansjp/OFL.txt ・ https://raw.githubusercontent.com/google/fonts/main/ofl/notoserifjp/OFL.txt ・ https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/LICENSE | Google Fonts main（2026-12-20） | OFL 1.1 | 検証済み |
| D5 | https://raw.githubusercontent.com/google/fonts/main/ofl/bizudgothic/OFL.txt ・ https://raw.githubusercontent.com/google/fonts/main/ofl/bizudpmincho/OFL.txt ・ https://raw.githubusercontent.com/coz-m/MPLUS_FONTS/master/OFL.txt ・ https://raw.githubusercontent.com/adobe-fonts/source-han-sans/release/LICENSE.txt ・ https://raw.githubusercontent.com/google/fonts/main/ofl/kleeone/OFL.txt | 各リポジトリ HEAD / 2026-12-20 | OFL 1.1 | 検証済み |
| D6 | https://moji.or.jp/ipafont/license/ ・ https://moji.or.jp/ipafont/faq ・ https://moji.or.jp/ipafont/ | IPA フォントライセンス v1.0、IPAex Ver.004.01（2019-04-26）、IPA フォント Ver.003.03 | IPA フォントライセンス v1.0 | 検証済み |
| D7 | https://raw.githubusercontent.com/facebookresearch/dinov3/main/LICENSE.md | Last Updated 2025-08-19 | DINOv3 License（OSI オープンソースではない） | 検証済み |

---

## E. 評価 OCR・CER・ハルシネーション指標

### E.1 日本語 OCR エンジンのライセンス・実行性・一次ベンチマーク

| エンジン（確認版） | コード | 学習済み重み | オフライン実行 | 対応・縦書き | 公式一次ベンチマーク（設定つき） | 検証区分 |
|---|---|---|---|---|---|---|
| **NDLOCR-Lite** v2.0.0（2026-11-24）、master `339d8e4…` | **CC BY 4.0** | README はプログラムを CC BY 4.0 と明記し、**同梱モデル使用時は DINOv3 License も遵守**と記載。PyPI 版は初回に NDL 配信 URL から ONNX を取得し SHA-256 検証 | 可能（GUI/同梱モデル）。PyPI 版は初回のみ DL 後オフライン可 | Windows 11 / macOS Sequoia / Ubuntu 22.04。日本語・英語・手書き、縦書き対応（`--enable-tcy`）。くずし字は NDL 古典籍 OCR 推奨 | 330 画像（33 区分）: **文字単位 F 値の中央値 0.9691**（CER ではない）。JaWildText handwriting_ocr 1,065 画像: **CER 0.1327**（縦書き 0.1776 / 横書き 0.1156、F 値 0.8927）。※数値は公式 README / CSV。v1.2.1 の F 値中央値は 0.9718 | 検証済み |
| **YomiToku** v0.16.3（2026-11-19）、main `6ba6a78…` | **CC BY-NC-SA 4.0** | **CC BY-NC-SA 4.0**（README にコード・HF 重みを明記） | 可能（HF から事前 DL し `download_model`／ローカル配置でオフライン）。Python 3.10+、PyTorch 2.5+、`--lite` で CPU | 日本語 7,000 字超・英語、縦書き・手書き。通常は GPU 推奨 | **ベンダー評価**（MLism ブログ）: JaWildText 手書き 6,002 行で 1−CER 95.9%（middle-v4）、行完全一致 64.4%、縦書き行完全一致 52.6%。独立査読評価は未確認。**競合 OCR/文書解析モデルの開発・学習・評価・ベンチマークを非営利でも禁止** | 検証済み（ライセンス・実行性）／ベンチはベンダー一次 |
| **PaddleOCR** v3.8.0（2026-12-03）、main `5cf9233…` | **Apache-2.0** | 確認した公式 HF モデルカード（PP-OCRv5/v6、PaddleOCR-VL-1.8）は **apache-2.0** | 可能（ローカルエンジン、`model_dir` 指定）。完全オフライン手順の専用公式ページは未確認 | Linux/Windows/macOS、Python 3.9+。PP-OCRv5 は日本語・縦書き・手書き・古籍対応を明記。PP-OCRv6 tiny は説明上日本語非対応（表に JP 列あり整合不明瞭） | 社内非公開ベンチの **Text recognition accuracy (%)**（定義式の記載なし）: PP-OCRv5_server_rec 日本語 0.7372 / Vertical Text 0.9314。v6_medium_rec 日本語 90.5 / v5_server 73.7。検出は v5_server 日本語 0.772、v6_medium 日本語 84.3（Blur 94.1）。`RecMetric` は `acc`（完全一致）と `norm_edit_dis`（rapidfuzz 正規化距離、`ignore_space=True`）を別々に返す | 検証済み |
| **Tesseract** 5.5.6（2026-12-19）、main `fd17c67…` | **Apache-2.0** | `tessdata` / `tessdata_fast` / `tessdata_best` とも **Apache-2.0**。`jpn_vert.traineddata` あり | 可能（完全ローカル） | Linux/Windows/macOS。100+ 言語。縦書きは `jpn_vert`＋`--psm 5` | **公式の日本語 CER ベンチマークは存在未確認**。参考の二次情報（ocrjp.com）では総合 CER 0.274（Tesseract 5.5.2、n=23） | 検証済み（ライセンス）／日本語公式ベンチは存在未確認 |

> **注意**: NDLOCR-Lite の公式 F 値（0.9691）は文字多重集合ベースの F 値であり、Zenn 記事の CER 40.22% とは指標もデータも別物。PaddleOCR の「accuracy」も定義が非公開の社内ベンチで、他エンジンの CER と直接比較できない。YomiToku の数値はベンダー自身による評価で、独立検証ではない。

### E.2 Zenn 記事・二次情報の扱い

- **acompany 記事**（https://zenn.dev/acompany/articles/ddf8677f09e252、2026-05-27 公開 / 05-29 更新）: XFUND 日本語（train+val）、CER と BBox F1、MacBook Air M2 (2022) CPU。数値は調査メモと一致（NDLOCR-lite CER 40.22% / 1.28 秒 / 76.66 MiB、YomiToku 22.05% / 12.44 秒 / 248.37 MiB、PaddleOCR 52.20% / 26.94 秒 / 361.13 MiB）。**二次情報（コミュニティ計測）**。モデル版・コミット、CER の正規化手順（NFKC・空白除去等）は本文から確認できず、XFUND はフォーム文書中心で縦書き・低画質の公式ベンチではない。
- **piment 記事**（https://zenn.dev/piment/articles/53710c5f3ed756、2026-04-03）: 現在の内容に調査メモのシナリオ別 CER（PaddleOCR 0.012/0.108/0.008/0.124、Tesseract 0.274/0.043/0.168/0.672/0.042）は存在しない。現在は 3 画像の `SCORE` 表のみで、NDLOCR-Lite 0.93 / PaddleOCR 0.15 / Tesseract 0.07（みんなで翻刻）等。**メモのシナリオ別数値は ocrjp.com の記事（2026-04-17 公開、2026-10-06 更新）と一致**しており、メモは出典を混在させた可能性が高い。いずれも二次情報のみ。
- NDLOCR-Lite v2 の一部二次記事が示す手書き CER（全体 0.268 等）は、2026-12-20 時点の公式 README（0.1327 / 0.1776 / 0.1156）と一致しない。公式値を採用する。

### E.3 CER の定義と正規化の慣行

- 定義: `CER = (S + D + I) / N`（S=置換、D=削除、I=挿入、N=正解文字数）。Levenshtein 編集距離に基づく。OCR-D 仕様・torchmetrics `CharErrorRate` で確認。
- STISR では `NED(P,G) = 1 − ED(P,G) / max(|P|, |G|)`（Real-CE 式(1)）と ACC を使用。TextZoom / TPGSR / Real-CE が踏襲。
- 実装ごとの差（日本語評価で重要）:

| 実装／プロトコル | 正規化 | 分母 | 集計 |
|---|---|---|---|
| NDLOCR 公式行内評価 | なし（XML の STRING をそのまま `nltk.edit_distance`） | 正解行長 `len(gt)` | 行ごとに正規化→ページ内平均→ページ中央値。行対応は IoU 最大 |
| NDLOCR-Lite F 値 | 特段の記載なし（文字多重集合） | — | 画像ごとの文字 Precision/Recall の F、区分中央値 |
| JaWildText Handwriting OCR | **Unicode NFKC＋改行・空白正規化** | 正解文字列長 | ページ単位 CER、`max(0, 1−CER)` |
| PaddleOCR `RecMetric` | 既定 `ignore_space=True`（半角スペース除去）。`is_filter` 時は英数字以外削除＋小文字化 | `norm_edit_dis` は `dist / max(len(pred), len(target))`、`acc` は完全一致 | 行単位平均 |
| ICDAR 2019 ArT | 英字 case-insensitive、中国語簡繁同一、空白・記号除去 | 1−N.E.D. | 領域マッチング後 |
| OCR-D | 正規化を限定せず CER／正規化 CER／FCA を定義 | n または i+s+d+c | ページ連結等 |

- **「空白除去 CER」は慣行の一つであり唯一の標準ではない**（PaddleOCR は半角スペース除去、JaWildText は改行・空白正規化、ICDAR ArT は空白・記号除去、NDLOCR 公式は無正規化）。
- 日本語特有の正規化（NFKC による全角英数・半角カナ・丸数字等の畳み込み、長音「ー」とダッシュ「—」、「っ」と「つ」、旧字体/新字体・異体字の包摂）について、**標準的にどう扱うかの一次資料は確認できず（未確認）**。評価プロトコルで明示的に定義する必要がある。
- **E 項の結論**: 評価ハーネスの CER は「NFKC 有無・空白/改行・記号・異体字/長音/小書きの扱い・分母（正解長 vs max 長）・集計（micro/ページ平均/中央値）・行対応」を事前登録し、PBI-22 の既存 `compute_cer`（空白除去 CER）との差分を明記する。NDLOCR 公式 F 値や PaddleOCR の accuracy を CER と混同しない。

### E.4 ハルシネーション（字形捏造）を測る既存指標

**結論: OCR／文書復元／STISR 分野で「字形ハルシネーション率」として確立・標準化された単一指標は、今回の探索範囲では未確認。** 既存研究は次の代理指標・枠組みを使っている（いずれも一次情報で確認、詳細は出典参照）。

| 指標／枠組み | 測るもの | ハルシネーションとの関係 | 検証区分 |
|---|---|---|---|
| CER/WER の内訳（I, S, D） | 挿入・置換・削除 | I/N は存在しない文字の追加の代理。S は通常の誤読と捏造を区別できない。CER>100% は挿入支配（反復・過生成）のサイン | 検証済み（OCR-D 仕様、OmniHandwritingOCR） |
| SpACER | `(Ê+D+I)/(2C)`（文字数ベクトル差＋削除＋挿入） | 挿入を明示的に含む。読み順非依存。「捏造」ラベルはない | 検証済み |
| 反復率 `R_rep` | 反復出力を返した画像の割合 | VLM OCR の repetition hallucination を画像単位で測る（CC-OCR） | 検証済み |
| KIE-HVQA | 劣化文書での読める文字精度・劣化文字精度・hallucination-free accuracy | 劣化領域で不確実性表明できるかを評価（VLM 向け） | 検証済み |
| SHC プロトコル | visible transcript vs full transcript、clipped macro CER、critical-span flag rate、empty-output rate | 視覚的に裏付けられない補完を operational flag として数える（IJDAR 2026） | 検証済み |
| Cross-script hallucination rate / artifact rate | 期待文字種と異なる文字種で出力した率等 | 文字種レベルの幻覚（GlotOCR Bench） | 検証済み |
| 1−NED / ACC（STISR） | 認識器出力の正規化編集距離・単語精度 | STISR の標準評価だが、捏造と通常誤読を分離しない | 検証済み |
| 定性エラー分類（spurious additions / semantic substitutions） | 見た目に自然だが原文にない語・名前・文の追加 | 定量指標は提案せず人手の定性分析（"When Low CER is Not Enough", arXiv:2607.24077） | 検証済み |
| GLYPH-SR（テキスト SR） | 「sharp strokes that alter glyphs」を hallucination と定義 | 専用率は定義せず、下流 OCR F1＋知覚指標で代理 | 検証済み |
| 物体/キャプション VLM 指標（CHAIR, POPE, HallusionBench, ALOHa） | 物体・説明の幻覚 | OCR の字形捏造には直接使えない | 検証済み |

**プロジェクト定義「ハルシネーション率 = 挿入・置換率」の位置づけ**:
- これは Levenshtein アラインメントの I と S を数える**プロジェクト固有の操作的代理指標**であり、既存の標準名・標準実装は確認できなかった。
- 利点: 正解にない文字の追加・置換を捉え、CER の内訳として再現可能。I は "spurious additions" や過生成と整合。
- 限界: **S は通常の視覚的誤読（例: 己/已、1/l）と文脈からの捏造を区別しない**。行分割・読み順・正規化の影響を受ける。SHC の visible vs full transcript、KIE-HVQA の不確実領域での拒否のような「視覚的裏付けの有無」は測れない。
- 提案: 少なくとも **`I/N`（純挿入率）、`S/N`（置換率）、`(I+S)/N`（プロジェクト定義）**、行レベル発火率、可能なら「正解に存在しない文字列断片の挿入」を分けて出力し、アラインメント・正規化を固定する。名称は「標準指標」とせず「CER の挿入・置換内訳に基づくプロジェクト定義指標」と明記する。

**評価 OCR の推奨（E 項の結論）**:
- 第一候補は **NDLOCR-Lite**（CC BY 4.0、縦書き対応、オフライン、公式 F 値・手書き CER あり）。ただし同梱モデル使用時は **DINOv3 License** の遵守（ライセンス文書の同梱・謝辞等）が必要で、モデル重みをクレートや成果物に同梱・再配布しない。
- **PaddleOCR**（Apache-2.0、モデルカード確認要）と **Tesseract**（Apache-2.0）は任意の補助評価器。PaddleOCR の公式数値は指標未定義の社内ベンチ、Tesseract は公式日本語 CER ベンチが存在未確認。いずれも自前の固定プロトコル評価が必須。
- **YomiToku は評価器に使わない**（CC BY-NC-SA 4.0 の非商用条件および競合 OCR/文書解析モデルの開発・学習・評価・ベンチマーク禁止に抵触するおそれ）。本体依存にもしない方針は妥当。
- 既定評価器は既存の `orono-tiny` を維持し、研究ハーネス側で NDLOCR-Lite / PaddleOCR / Tesseract を任意接続する。

### E.5 出典（E）

| ID | URL | 版／コミット／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| E1 | https://github.com/ndl-lab/ndlocr-lite ・ README ・ LICENCE ・ `evaluation_jptype.csv` ・ https://lab.ndl.go.jp/data_set/r4ocr/r4_software ・ https://lab.ndl.go.jp/news/2026/2026-11-24 | v2.0.0, 2026-11-24 / master `339d8e4…` | CC BY 4.0＋DINOv3 License（同梱モデル） | 検証済み |
| E2 | https://github.com/kotaro-kinoshita/yomitoku ・ README ・ `docs/commercial_use_guideline.ja.md` ・ https://www.mlism.com/blog/tech/yomitoku-pro-lite-gpu-marketplace ・ https://www.mlism.com/blog/tech/yomitoku-recognizer-v5-update | v0.16.3, 2026-11-19 / main `6ba6a78…` | CC BY-NC-SA 4.0（コード・HF 重み）、競合モデル利用禁止 | 検証済み（ライセンス）／ベンチはベンダー一次 |
| E3 | https://github.com/PaddlePaddle/PaddleOCR ・ `docs/version3.x/algorithm/PP-OCRv5/PP-OCRv5.en.md` ・ `.../PP-OCRv6/PP-OCRv6.en.md` ・ `ppocr/metrics/rec_metric.py` ・ HF `PaddlePaddle/PP-OCRv5_server_rec` 等 ・ https://arxiv.org/abs/2603.24373 | v3.8.0, 2026-12-03 / main `5cf9233…` | Apache-2.0（確認したモデルカード） | 検証済み |
| E4 | https://github.com/tesseract-ocr/tesseract ・ https://github.com/tesseract-ocr/tessdata_best 等 ・ https://tesseract-ocr.github.io/tessdoc/ImproveQuality.html | 5.5.6, 2026-12-19 / main `fd17c67…` | Apache-2.0（コード・traineddata） | 検証済み |
| E5 | https://zenn.dev/acompany/articles/ddf8677f09e252 ・ https://zenn.dev/piment/articles/53710c5f3ed756 ・ https://ocrjp.com/blog/ocr-accuracy-benchmark | 2026-04〜05 公開 | ブログ記事 | 二次情報のみ |
| E6 | https://arxiv.org/abs/2603.27942 ・ https://github.com/llm-jp/jawildtext ・ `docs/evaluation.html` | 2026 | 未確認（参照のみ） | 検証済み（評価手順） |
| E7 | https://ocr-d.de/en/spec/ocrd_eval.html ・ https://lightning.ai/docs/torchmetrics/stable/text/char_error_rate.html ・ https://rrc.cvc.uab.es/?ch=14&com=tasks ・ https://www.unicode.org/reports/tr15/ | 取得時点 | 仕様・ドキュメント | 検証済み |
| E8 | https://arxiv.org/abs/2506.20168 ・ https://link.springer.com/article/10.1007/s10032-026-00620-7 ・ https://arxiv.org/abs/2412.02210 ・ https://arxiv.org/abs/2607.24077 ・ https://arxiv.org/abs/2510.26339 ・ https://arxiv.org/abs/2603.25761 | 各版（取得時点） | 論文 | 検証済み |

---

## F. Rust 推論基盤（tract-onnx 0.23.x / rten / burn / candle）

### F.1 基本比較

| 項目 | tract-onnx 0.23.x | rten | burn + burn-onnx | candle + candle-onnx |
|---|---|---|---|---|
| 確認版・公開日 | **0.23.12**（2026-12-18）。**0.23.11 は存在**（2026-11-27） | **0.28.0**（2026-11-08） | burn **0.22.1**（2026-10-20）、0.23.0-pre.3（2026-11-30）。burn-onnx **0.22.0**（2026-10-06） | candle-core / candle-onnx **0.11.1**（2026-10-31） |
| ライセンス | MIT OR Apache-2.0 | MIT OR Apache-2.0（crates.io/Cargo.toml。GitHub 検出は Apache-2.0） | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| 純 Rust 度（既定 CPU） | **△** Rust 本体＋`tract-linalg` がビルド時に `cc` で手書き SIMD の `.S`/`.c` をコンパイル（C コンパイラ／アセンブラ必要）。C++・ONNX Runtime は不要 | **◎** 全依存 Rust、build-dependencies なし、CPU SIMD 自前 | backend 次第。**burn-flex は完全 Rust**。`burn-cpu`（CubeCL）は LLVM JIT、LibTorch は C++ | **○/△** candle-core 既定 CPU は pure Rust の `gemm`。**candle-onnx は protoc が必要** |
| CPU 推論 | 対応（SIMD、multi-thread、WASM） | CPU のみ。SIMD（AVX2/AVX-512/NEON/WASM SIMD）、既定マルチスレッド | Flex（eager、fusion なし）、CubeCL CPU（LLVM JIT・fusion） | CPU 対応（CUDA/Metal/MKL/Accelerate は feature 次第） |
| ONNX の扱い | **直接ロード・最適化・実行**（`tract::onnx()`） | **直接ロード**（`onnx_format` が既定 feature、`.rten` は opt-in） | **`burn-onnx` によるビルド時コード生成**（ONNX ランタイムは同梱しない） | `candle-onnx` の限定 eager 評価器 |
| 既知の注意 | `tract-linalg` の `cc` ビルド依存。旧 `Upsample` 独立対応は未確認 | **GroupNormalization 非対応**（レジストリに受理アームなし）。CPU のみ。動的 Resize の形状不具合報告（issue #1199） | 静的 shape 寄り。`auto_pad=SAME_*`＋動的次元でエラー事例（issue #18）。モデルごとの生成コードのコンパイル時間・サイズ未評価 | ConvTranspose、DepthToSpace、GroupNorm、LayerNorm、InstanceNorm、Einsum、GlobalAveragePool、Attention が受理アームに見つからない。Resize は 4D・nearest/asymmetric 限定と報告 |

> tract の `cc` ビルドは、`linalg/Cargo.toml` の `[build-dependencies] cc` と `linalg/build.rs` が `.S`/`.c` をコンパイルすること、および `tract-onnx` の `build-proto.rs`／default feature `transformers` を直接確認した。**「C/C++ ネイティブ依存なし」という表現は、C++ ランタイムや ONNX Runtime への依存がないという意味では正しいが、ビルドに C ツールチェーン（macOS では clang）を要する点を AGENTS.md の表現と整合させる必要がある**。

### F.2 対象演算子の対応（一次ソース確認）

| 演算子 | tract-onnx 0.23.12 | rten 0.28 / main | burn-onnx main | candle-onnx 0.11.1 |
|---|---|---|---|---|
| Conv 2D / depthwise / grouped | ✓ | ✓（depthwise 専用実装あり） | ✓ | ✓（groups 詳細未確認） |
| ConvTranspose | ✓ | ✓ | ✓ | **✗** |
| DepthToSpace（PixelShuffle） | ✓ | ✓ | ✓ | **✗** |
| Resize（nearest/bilinear/bicubic） | ✓（opset 10〜18+） | ✓ | ✓ | **△**（4D・nearest、asymmetric 限定と報告） |
| Upsample（旧 ONNX） | 独立登録は未確認 | ✓ | ✓ | ✗ |
| GroupNormalization | ✓ | **✗** | ✓ | **✗** |
| LayerNormalization | ✓ | ✓ | ✓ | **✗** |
| InstanceNormalization | ✓ | ✓ | ✓ | **✗** |
| BatchNormalization | ✓ | ✓ | ✓ | ✓ |
| GELU | ✓ | ✓ | ✓ | ✓ |
| SiLU / Swish | ✓ | ✓ | ✓ | △（Sigmoid+Mul 分解なら可） |
| Sigmoid / Softmax | ✓ | ✓ | ✓ | ✓ |
| MatMul / Gemm / Einsum / Transpose | ✓ | ✓ | ✓ | MatMul/Gemm/Transpose ✓、**Einsum ✗** |
| AveragePool / MaxPool / GlobalAveragePool | ✓ | ✓ | ✓ | Avg/Max ✓、**GlobalAveragePool ✗** |
| Attention（ONNX op） | ✓（`transformers` feature 既定 ON） | main に登録あり（0.28.0 公開 op 一覧での有無は未確認） | ✓ | ✗ |
| 量子化 | QLinearConv 等 Q8/Q4 系 | int8、int4 初期対応 | QLinearConv 等の表記あり（未検証） | 量子化 op 未対応 |

**モデル種別ごとの適合性**:
- **畳み込み系 SR（Conv/DepthToSpace/Resize）**: tract ✓、rten ✓、burn-onnx ✓（静的 shape 前提）、candle-onnx ✗（ConvTranspose/DepthToSpace/bilinear Resize 欠落）。
- **NAFNet-lite（depthwise Conv、SimpleGate=Split+Mul、SCA=GlobalAveragePool+Conv+Sigmoid+Mul、LayerNorm、ConvTranspose/PixelShuffle）**: tract ✓、rten **条件付き**（GroupNorm 版は不可、LayerNorm 版なら可、Resize 動的形状に注意）、burn-onnx ✓（静的 shape なら）、candle-onnx ✗。
- **Depthwise-separable U-Net（depthwise/pointwise Conv、ConvTranspose/Resize、BatchNorm/GroupNorm/InstanceNorm、ReLU/SiLU、Pool、Concat、Pad、Add）**: tract ✓、rten 条件付き（GroupNorm 不可、BatchNorm/InstanceNorm 可）、burn-onnx ✓、candle-onnx ✗。
- **Attention ボトルネック付き U-Net**: tract ✓、rten MatMul/Softmax/Transpose/Einsum 可（ONNX `Attention` 単体 op は未確認）、burn-onnx ✓、candle-onnx 一部可（Einsum/Attention 不可）。
- dtype・shape: tract は f16/bf16・量子化・シンボリック次元を扱う。rten は f32・int8、f16 は部分的（重みは f32 変換）、bf16 重みは main の Unreleased。burn-onnx は opset 1〜24 を対象と主張するが動的形状の制約あり。candle-onnx は dtype マップはあるが演算子不足が主ボトルネック。

### F.3 CPU 速度の公開事例

- **4 者を同一モデル・同一 CPU・同一条件で比較したデータは存在未確認**。以下は条件が異なる参考値であり、横並び比較には使えない。
- **tract**: 公式 README の夜間ベンチは相対速度のみ（例: MobileNet v2 / Cortex-A53 multi-thread 3.2×、2026-08 比、絶対 ms なし）。v0.23.12 CHANGELOG では depthwise Conv の NHWC 閾値変更で Cortex-A76・PP-HumanSeg / LP-XS / RVM が +7〜10%、MobileNetV2 −3〜5%。第三者ベンチ（Raspberry Pi 5、MobileNetV2 224×224、Burn 0.13 経由の古い tract-onnx）は tract-onnx 1 thread 101.40ms / 4 threads 101.76ms、ONNX Runtime 45.35ms → 20.34ms（二次情報のみ）。
- **rten**: 開発者回顧（2024）では中程度の Intel i5 で ONNX Runtime より概ね 20% 遅い（モデル名・CPU 型番・スレッド数明示なし）。2025 年回顧では M3 MacBook Pro で parakeet-rs 等が「元とほぼ同じ速度」、M3 Pro で ONNX Runtime と概ね同水準（二次情報のみ）。第三者 issue（ocrs 0.13.1 / rten 0.26、Core Ultra 5 245K、US Letter 300dpi 4 ページ、テキストスキャン OCR）: 14 スレッドで 5.0 秒/4 ページ（約 1.2 秒/頁）、1 スレッドで 32.2 秒/4 ページ（約 8 秒/頁）。検出ステージは約 85ms/頁（二次情報のみ）。
- **burn-flex**: 公式ベンチ（Apple M3 Max、報 commit `5561bf539`、検索スニペット経由のため二次情報のみ）で演算子単位の数値（Conv2d 3×3 で NdArray 比 1.1〜3.7× 等）。モデル全体の SR/U-Net 実測は未確認。
- **candle**: 公式 CPU モデルベンチマークは未確認。第三者の Nomic Embed 比較（candle 0.11 vs tract 0.23.8、CPU、条件詳細不明、二次情報のみ）では 128 tokens で candle 364.2ms / tract 461.0ms 等。別 ADR（Apple Silicon、二次情報のみ）では手書き Candle OCR が ORT CPU より 1.8〜3.6× 遅いとの報告。
- **参考**: NAFNet の公開 CPU 事例は別項 G（Raspberry Pi 5、SIDD デノイズ、256×256 で 1,039.8ms/タイル）。本プロジェクトの 150 DPI 片面 2〜3 秒/頁の達成を外部数値で保証するものではない。

### F.4 Rust 推論基盤の結論（PBI-23/PBI-33 向け）

1. **tract-onnx 0.23.11 は存在し、直接 ONNX を読める。演算子網羅性（GroupNorm・Attention・量子化・動的 shape）は最も広い。** ただし `cc` によるビルド時 C/asm コンパイルを許容するか、AGENTS.md の「純 Rust」定義を「C++ ランタイム／ONNX Runtime 非依存（ビルドに C コンパイラは使用可）」と明文化する必要がある。
2. **rten 0.28.0 は厳密な純 Rust 志向の第一代替。** GroupNorm を使わない設計（LayerNorm/InstanceNorm/BatchNorm）と静的 shape を守れば、Conv/DepthToSpace/Resize/LayerNorm/InstanceNorm/GAP/Einsum 等を備える。GroupNorm 版 NAFNet は不可。
3. **burn + burn-onnx（Flex 既定）** は、モデルごとのビルド時コード生成と静的 shape を許容できるなら有力。動的 shape と `auto_pad=SAME_*` の互換性検証が必要。
4. **candle-onnx** は今回の 3 モデル種別を ONNX のまま動かすには演算子不足が大きい。採用するなら `candle-core` API での手移植が必要。

### F.5 出典（F）

| ID | URL | 版／コミット／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| F1 | https://crates.io/api/v1/crates/tract-onnx ・ https://github.com/sonos/tract/tree/v0.23.12 ・ `CHANGELOG.md` ・ `linalg/Cargo.toml` ・ `linalg/build.rs` ・ `onnx/Cargo.toml` ・ `onnx/src/ops` | **v0.23.12**（2026-12-18）、v0.23.11（2026-11-27、tag `f521482…`）、commit `0a2327c…` | MIT OR Apache-2.0 | 検証済み |
| F2 | https://crates.io/api/v1/crates/rten ・ https://github.com/robertknight/rten ・ `crates/rten/Cargo.toml` ・ `crates/rten/src/op_registry/onnx_registry.rs` ・ `CHANGELOG.md` | **0.28.0**（2026-11-08） | MIT OR Apache-2.0 | 検証済み |
| F3 | https://crates.io/api/v1/crates/burn ・ https://crates.io/api/v1/crates/burn-onnx ・ https://github.com/tracel-ai/burn ・ https://github.com/tracel-ai/burn-onnx ・ `SUPPORTED-ONNX-OPS.md` | burn 0.22.1（2026-10-20）、burn-onnx 0.22.0（2026-10-06） | MIT OR Apache-2.0 | 検証済み |
| F4 | https://crates.io/api/v1/crates/candle-core ・ https://crates.io/api/v1/crates/candle-onnx ・ https://github.com/huggingface/candle ・ `candle-onnx/src/eval.rs` | candle-core/onnx **0.11.1**（2026-10-31） | MIT OR Apache-2.0 | 検証済み |
| F5 | 第三者ベンチ・issue: https://github.com/robertknight/rten/issues/1199 ・ https://github.com/tracel-ai/burn-onnx/issues/18 ・ https://github.com/jaweed3/edge-burn-benchmark ・ https://github.com/storytold/pdfcraft/issues/2285 ・ https://github.com/zeroaltitude/theseus/blob/main/docs/benchmarks/2026-10-01-retrieval-embedding-engines.md ・ https://robertknight.me.uk/posts/rten-2024 ・ https://robertknight.me.uk/posts/rten-2025 | 取得 2026-12-20 | issue・ブログ | 二次情報のみ |

---

## G. 軽量文書復元（1〜5M パラメータ・同一解像度・CPU 速度）

### G.1 モデル候補の比較

| モデル | 主タスク | 入出力解像度 | パラメータ数 | 代表結果（データセット／指標） | コード／重みのライセンス | 検証区分 |
|---|---|---|---:|---|---|---|
| **NAFNet width32 / 36 blocks** | 自然画像デブラー・デノイズ（文書専用ではない） | 同一解像度 | **17.11M** | GoPro PSNR 32.8705 / SSIM 0.9606、SIDD 39.9672 / 0.9599 | コード **MIT＋BasicSR 部分 Apache-2.0**。**重み独立ライセンス未確認**（Issue #194 未回答） | 検証済み／重み不明 |
| **NAFNet width64 / 36 blocks** | 同上 | 同一解像度 | 約 67.89M（README に数値記載なし、既存集計は二次情報） | GoPro 33.7103 / 0.9668、SIDD 40.3045 / 0.9614 | 同上 | 性能検証済み／パラメータ数は二次情報のみ |
| **NAFNet-C16-L14 / C16-L28**（AIM 2025） | 実世界単一画像デブラー（**RSBlur、自然画像**） | 同一解像度、1920×1200 で評価 | **2.68M / 4.35M** | RSBlur PSNR 32.23 / 0.836（L14）、32.42 / 0.840（L28）。RTX 3090 で 52.50 / 61.44ms | 論文 CC BY-NC-SA 4.0。学習設定・コード・重みの個別条件は未確認 | 検証済み（論文）／文書タスクは未実施 |
| **NAFNet width16 / 7 blocks**（原典 raw denoising） | raw 画像デノイズ | 同一解像度 | 原典にパラメータ数記載なし（1.1 GMACs） | 4Scenes PSNR 40.05 / SSIM 0.977（PMRID 39.76 / 0.975） | 原典 NAFNet と同じ | 検証済み |
| **SauvolaNet** | 劣化文書二値化 | 同一解像度 | **40K** | DIBCO 2011（平均 574×1104）FM 94.32%、p-FM 96.40%、PSNR 20.55dB、DRD 1.97 | コード **MIT**。`pretrained_models/` 同梱、重み独立条項なし | 検証済み |
| **DocRes** | 5 タスク統合（dewarp/deshadow/appearance/deblur/binarization） | 同一解像度（最大 1600×1600、可変対応） | **15.2M** | DIBCO'18 FM 89.8% / pFM 94.3% / PSNR 19.3dB（補足 Table 2、DTSPrompt＋multi-task） | コード **MIT**。重みリポジトリ配布、独立条項なし | 検証済み |
| **DocDiff** | デブラー・デノイズ・二値化・透かし／印章除去 | 同一解像度（デブラーは 300×300→304×304 pad） | **8.20M**（CP 4.03M＋HRR 4.17M） | Document Deblurring Dataset（Hradiš 2015）PSNR 23.28dB / SSIM 0.9505（8.20M 構成、Table 1） | コード **MIT**。`checksave/` に重み同梱、独立条項なし | 検証済み |
| **DE-GAN** | 二値化・クリーニング・デブラー・透かし除去 | 同一解像度（256×256 パッチ） | 約 30M（DocRes 補足 Table 1 の比較値、原典明記なし） | DIBCO 2013 PSNR 24.9dB、F-measure 99.5%、DRD 1.1 | コード **GPL-3.0＋README 学術研究用途のみ（商用は著者連絡）** | 性能・ライセンス検証済み／パラメータ数は二次情報のみ |
| **DocEnTr** Small/Base/Large | 文書二値化（ViT encoder-decoder） | 同一解像度 | **17M / 68M / 255M** | DIBCO 2017 Base: PSNR 18.69dB / FM 91.66% / DRD 2.63 | コード **CC BY-NC 4.0**（非商用） | 検証済み |
| **BEDSR-Net** | 文書シャドウ除去 | 同一解像度 | 未確認 | SDSRD（合成 8,309 組）等、PSNR/SSIM/OCR Levenshtein | 公式実装・重み・ライセンス未確認 | 未確認 |

### G.2 日本語文書の同一解像度復元

| 研究 | 対象・タスク | モデル規模 | 数値 | ライセンス | 検証区分 |
|---|---|---|---|---|---|
| **DKDS**（arXiv:2511.09117v1、IJDAR 2026） | 崩し字古典籍の二値化（印章重畳劣化） | 未確認 | v1 の GAN ベースライン: FM 98.11%、p-FM 98.14%、PSNR 26.53dB、DRD 0.82、ASM 80.49 | データ・サイト **CC BY-SA 4.0**（原典 CODH も同） | 検証済み（v1）／モデル規模未確認 |
| **Yoshizu et al., npj Heritage Science** | 日本語古写本の汚れ・退色・裏写り復元（DDRM＋カラーマスク） | 軽量ではない（パラメータ数未確認） | 二値化ベース DDRM 比で平均 PSNR +10dB、SSIM +0.17、LPIPS 0.49→0.28 | 論文 **CC BY-NC-ND 4.0**（非商用・改変禁止）、元データ CODH | 検証済み |

- **近現代日本語のスキャン文書デブラー**、**「低解像度スキャン向け」と明記した同一解像度復元研究**は、今回の探索範囲では**存在未確認**。
- 縦書き・低画質を対象にした合成データは C 項の Synth-JDoc があるが、復元モデルの精度評価ではない。

### G.3 1〜5M と CPU 数秒/頁の判定

- **1〜5M・同一解像度・文書特化 end-to-end モデルは存在未確認**。
  - 5M 以下で確認できたのは、(a) SauvolaNet 40K（二値化専用）、(b) DocDiff の HRR モジュール 4.17M（Coarse Predictor が作った低周波復元の精細化部品、単体では復元不可）、(c) NAFNet-C16-L14 / L28（2.68 / 4.35M、**自然画像 RSBlur**、文書未検証）。
  - 文書専用フルモデルはすべて 5M 超: DocDiff 8.20M、DocRes 15.2M、DocEnTr 最小 17M、DE-GAN 約 30M、NAFNet 公式最小 width32 17.11M。
  - 原典 NAFNet に「NAFNet-lite」という公式モデルはなく、raw denoising で width16・7 blocks・1.1 GMACs の縮小構成を報告（パラメータ数は原典に記載なし）。1.1〜65 GMACs にスケール可能と記載。
- **CPU 数秒/頁の一次報告は存在未確認**。
  - 確認できたのは NAFNet の GPU 時間（RTX 3090、1920×1080 で 280ms/画像、Issue #165。初報 4000ms は訂正済み）、NAFNet-SIDD-width32 の LiteRT モデルカード（**Raspberry Pi 5 Model B Rev 1.1、CPU/XNNPACK、4 threads、fp16、256×256、SIDD デノイズ**で **1,039.8ms/タイル**中央値、150 runs、2026-08-31）等。
  - プロジェクト内部の PBI-16 ゲート結果メモにある「NAFNet width32 変換モデル、tract-onnx 0.23.11 で約 0.30 秒/256×256 タイル、A4 換算概算 10.5 秒/頁」は**未公開の内部参考値**であり、外部一次情報としては扱わない。0.30 秒/タイルで 10.5 秒/頁は 35 タイル分に相当し、A4 150 DPI（約 1240×1754）の 256×256 タイル数（5×7=35）と整合する。300 DPI では約 140 タイル（約 42 秒/頁）になるため、解像度前提の明記が必要。
  - 文書復元・デブラー・二値化の論文で CPU 機種・スレッド数・解像度・batch を伴う秒/頁を報告したものは見つからなかった。処理時間を省略したサーベイ（arXiv:2401.11831）もある。

### G.4 出典（G）

| ID | URL | 版／コミット／日付 | ライセンス | 検証区分 |
|---|---|---|---|---|
| G1 | https://arxiv.org/abs/2204.04676 ・ https://github.com/megvii-research/NAFNet ・ Issues #194 / #165 ・ https://arxiv.org/abs/2510.12788 ・ https://huggingface.co/litert-community/NAFNet-SIDD-width32-LiteRT | NAFNet v4 2022-08-01、AIM 2025 v1 2025-10-14 | コード MIT＋BasicSR Apache-2.0、論文 CC BY-NC-SA 4.0（AIM）、重み独立条項未確認（#194） | 検証済み／重みは未確認 |
| G2 | https://arxiv.org/abs/2105.05521 ・ https://github.com/xujli/SauvolaNet-torch ・ https://github.com/Leedeng/SauvolaNet | v1 2021-05-12 | 論文 arXiv non-exclusive、コード MIT | 検証済み |
| G3 | DocRes: https://arxiv.org/abs/2405.04408 ・ https://github.com/ZZZHANG-jx/DocRes ・ DocDiff: https://arxiv.org/abs/2305.03892 ・ https://github.com/Royalvice/DocDiff ・ DocEnTr: https://arxiv.org/abs/2201.10252 ・ https://github.com/dali92002/DocEnTR ・ DE-GAN: https://arxiv.org/abs/2010.08764 ・ https://github.com/dali92002/DE-GAN | 各版（取得時点） | DocRes MIT、DocDiff MIT、DocEnTr CC BY-NC 4.0、DE-GAN GPL-3.0＋学術限定 | 検証済み |
| G4 | https://arxiv.org/abs/2511.09117 ・ https://github.com/RuiyangJu/DKDS （commit `628833c…`） ・ https://www.nature.com/articles/s40494-025-02214-8 | v1 2025-11-12、2025/2026 | DKDS データ CC BY-SA 4.0、npj 論文 CC BY-NC-ND 4.0 | 検証済み |
| G5 | https://arxiv.org/abs/2401.11831 ・ https://github.com/IsHYuhi/BEDSR-Net_A_Deep_Shadow_Removal_Network_from_a_Single_Document_Image | 2024-01-22 ほか | 論文 arXiv non-exclusive、非公式実装 | 検証済み／BEDSR は未確認 |

---

## H. 推奨アーキテクチャ候補（3 つ以内）

> 以下は上記の一次情報から導く**設計候補**であり、性能は未実測。PBI-23 の学習・実測で検証する前提。外部の学習済み重みは一切使わない。

### 候補 1（主候補）: 軽量 NAFNet-lite / depthwise-separable U-Net（同一解像度・1〜5M・ゼロから学習）＋ tract-onnx

- **構成**: 同一解像度（scale=1）の depthwise-separable U-Net または NAFNet の C16 相当（width 16〜32、blocks 数削減、パラメータ 1〜5M）。NAFBlock の SimpleGate（Split+Mul）・SCA（GlobalAveragePool＋Conv＋Sigmoid＋Mul）を簡略化。正規化は **LayerNorm または InstanceNorm** を基本にし、GroupNorm を使わない（rten 代替を確保するため）。色保護のため RGB 全体ではなく「輝度復元＋色差保持」または保護マスクブレンドも候補。
- **根拠**:
  - §G: AIM 2025 で NAFNet-C16-L14/L28 が 2.68M / 4.35M で実在（自然画像 RSBlur、文書ではない）。DocDiff HRR 4.17M は部品であり単体で使えない。1〜5M の文書特化フルモデルは存在未確認なので、**合成データでゼロから学習する本プロジェクトの検証対象として妥当**。
  - §F: 必要演算子（depthwise Conv、Split/Mul、GlobalAveragePool、LayerNorm、ConvTranspose/PixelShuffle、Pad、Add）は tract-onnx で対応。rten でも GroupNorm を避ければ条件付きで対応可能。NAFNet コードは MIT（BasicSR 部分 Apache-2.0）だが、**重みは使わない**（Issue #194 未回答）。
  - §C: 学習は Real-ESRGAN 型二次劣化＋sinc を含む自前合成プロファイルで行い、OCR CER・トポロジー・ハルシネーション・保護指標で評価する。
- **リスク・注意**: 文書での性能報告はなく、CPU 2〜3 秒/頁は未実測。PBI-16 の内部参考値（width32 で 10.5 秒/頁）からすると、width32 では予算超過の可能性が高く、**width16 以下・タイル・単一スレッド/複数スレッド・量子化の実測が必須**。著作権クリーン性は「自前学習＋OFL フォントの合成のみ」で確保する。

### 候補 2: 古典ベースライン（`--enhance-text`）＋保護マスク併用の領域限定ハイブリッド（oracle 領域から開始）

- **構成**: 文字領域（まず合成メタデータの oracle bbox）だけに候補 1 の小型モデルを適用し、背景・図版・色文字・裏写り領域は古典ベースラインまたは原画像を維持。境界はフェザー合成。検出失敗・低信頼時は古典／原画像へフォールバック。後から権利クリーンな検出器へ差し替える。
- **根拠**:
  - §G: 全頁タイル処理は CPU 予算・保護指標の両面で不利。文書復元モデルの CPU 秒/頁の一次報告が存在未確認であり、処理面積を文字領域に絞る方が予算内に入る可能性が高い。PBI-31 の仮説と整合。
  - §D/E: 保護領域の色・淡灰・裏写りを壊さない設計は、PBI-22 の保護指標と整合。検出器は NDLOCR-Lite（CC BY 4.0＋DINOv3）や PaddleOCR 検出（Apache-2.0、モデルカード確認要）が候補だが、**外部重みを持ち込むことになるため、研究ハーネス側の任意機能に限定**し、まず oracle bbox で上限性能を測る。権利・サイズの面で不明な検出器は使わない。
- **リスク・注意**: 縦書き回転正規化（90 度回転→復元→逆回転）を裏付ける一次研究は存在未確認（§B/C）。日本語 STISR ベンチも存在未確認。**PBI-31 で自前合成データによる実測が必要**。境界アーティファクト・検出漏れの評価も必要。

### 候補 3（補助・安全側）: SauvolaNet 型の超軽量二値化／テキストマスク branch（自前再学習）と復元の分離

- **構成**: SauvolaNet 型（約 40K パラメータ、同一解像度、文書二値化）の軽量ネットワークを自前合成データで学習し、テキストマスクまたは二値化出力を得る。復元モデル（候補 1）の適用マスク・保護マスク・評価用字形トポロジーと併用する。必要に応じて二値化出力を評価補助に使う。外部の学習済み SauvolaNet 重みは使わず、コード（MIT）の考え方を参照して自前実装／再学習する。
- **根拠**:
  - §G: SauvolaNet は 40K で同一解像度・DIBCO 実績（FM 94.32% 等）があり、1〜5M の枠内で唯一の「文書向け・同一解像度」軽量モデル。Code は MIT。ただし重み同梱の独立条項がないため重みは使わない。
  - §G/§E: 二値化・テキストマスクは文字領域限定、字形トポロジー評価、ハルシネーションの可視化に使える。処理コストが小さいため CPU 予算の余裕を作れる。
- **リスク・注意**: 二値化はグレースケール復元そのものではなく、写真・淡灰図版・色文字を落とす可能性がある。保護指標と併用し、白黒化を最終出力にしない。日本語縦書き・低画質での効果は未確認（DIBCO は英語系文書中心）。DIBCO データは外部実データのため学習に使わない。

### 推奨しない方向

- **DualTSR / TOLA / DiffTSR / TADiSR / DocPristine / MARCONet++ 等の大規模拡散・Transformer モデルを既定経路にすること**。パラメータ規模（DualTSR 203M、TOLA 復元モジュール 876M、DiffTSR 1.23B 等）、GPU 前提の推論時間（132ms / 0.1319s は RTX/A100 等）、コード・重みのライセンス不明または非商用・未公開、外部データ依存のいずれかが本プロジェクトの制約（CPU 2〜3 秒/頁、1〜5M、権利クリーン、学習済み重み不使用）と相容れない。研究上の参考・将来の GPU 任意モードに留める。

---

## I. 採用してはいけない資産の一覧と理由

> 「採用しない」は、コード・重み・データを本プロジェクトの成果物（クレート、学習モデル、評価データ、配布物）に組み込まないことを意味する。ライセンスが不明なものは商用可否を断定せず、**安全側で不採用**とする。

### I.1 ハード制約で不採用

| 資産 | 種類 | 条件・ライセンス | 採用しない理由 | 検証区分 |
|---|---|---|---|---|
| **YomiToku** のコード・HF 重み・出力 | OCR エンジン | **CC BY-NC-SA 4.0**。競合 OCR/文書解析モデルの開発・学習・評価・蒸留・ベンチマークを非営利でも禁止 | 非商用限定。評価器としての利用も競合モデル評価禁止に抵触するおそれ。商用・再配布不可 | 検証済み |
| **DE-GAN** のコード・重み | 文書復元 | **GPL-3.0**、README「学術研究用途のみ、商用は著者へ連絡」 | MIT/Apache-2.0 公開クレートと非互換。商用・再配布の条件が不明確 | 検証済み |
| **DocEnTr** のコード・重み | 文書二値化 | **CC BY-NC 4.0** | 非商用限定。商用製品・OSS 配布に不適合 | 検証済み |
| **MARCONet / MARCONet++** のコード・重み・RealCE-1K | 中国語 STISR | **S-Lab License 1.0**（非商用のみ、商用は要連絡）。182 フォントのライセンス不明 | 非商用。学習データのフォント権利も不明。商用・再配布不可 | 検証済み |
| **RealCE / RealCE-1K** データ、**Real-CE 学習データ** | 評価・学習データ | 非商用学術研究のみ、再配布禁止 | 商用・再配布不可。外部実データ不使用の原則にも反する | 検証済み |
| **DocACE-Real** データ、DocPristine のコード・重み | 文書補正 | DocACE-Real は非商用学術研究のみ・申請制。コードは LICENSE なし、重み未公開 | 非商用・申請制。ライセンス不明のコード/重み | 検証済み |
| **Text Gestalt / FudanOCR** のコード・重み | STISR | コード **LICENSE なし**、重み Baidu NetDisk で条件不明 | 明示ライセンスなし＝自由な商用・再配布不可と解釈すべき。論文 CC BY 4.0 はコード・重みに及ばない | 検証済み |
| **TTPSR** の論文・図表の再配布、コード（未公開） | STISR | 論文 **CC BY-NC-ND 3.0 IGO**、コード・重み存在未確認 | 非商用・改変禁止。コード・重みなし | 検証済み／存在未確認 |
| **TADiSR** の HF 重み、FTSR データ | テキスト対応 SR | 重み `license: other`（研究利用のみ、Kolors 等のベース条件）、FTSR 配布未確認、Real-CE を含む | 商用条件がベースモデル依存で不明。研究利用のみ。外部実データ依存 | 検証済み |
| **TOLA** 学習済み重み、**DualTSR** 公式コード・重み | STISR | TOLA 重みは存在未確認（コードは MIT）。DualTSR は公式コード・重み未公開 | 重みのライセンス未確認／未公開。DualTSR 非公式再現は LICENSE なし | 検証済み／存在未確認 |
| **TextZoom** データ | 評価・学習データ | リポジトリに LICENSE なし（未確認） | ライセンス不明。外部実データ不使用の原則にも反する | 未確認 |
| **外部の事前学習済み認識器重み**（PaddleOCR、TextZoom 学習済み CRNN/MORAN/ASTER、TransOCR 等）を**学習時の補助損失に使うこと** | 事前学習重み | 各配布元の条件、ライセンス不明を含む | PBI-30 の制約（合成 train split のみで自前学習）。ライセンス・学習データ権利が不明なものを持ち込まない | 検証済み（方針） |
| **NDLOCR フル版の非公開学習データ**、**NDL/CODH の外部実データ** | 学習・評価データ | 非公開／PDM・CC BY-SA 等でも外部実データ | 本プロジェクトは「自前合成のみ・外部実データ不使用」が原則（ライセンスが許容的でも組み込まない） | 検証済み |
| **Real-ESRGAN / BSRGAN / DocRes / DocDiff / NAFNet / SauvolaNet の学習済み重み** | 復元重み | 各コードは BSD-3 / Apache-2.0 / MIT / MIT / MIT+Apache-2.0 / MIT だが、**重みの個別ライセンスは未確認**（NAFNet は Issue #194 未回答） | 重みの商用・再配布条件を確認できない。研究計画書 §1 に記載された PBI-16 ゲート結果でも、Real-ESRGAN/SwinIR/DocDiff/DE-GAN 等が学習データ権利・研究専用条件で不通過、NAFNet は上流重みの許諾が未明示（内部情報）。重みは使わず、コードの仕様参照・自前再実装に留める | 検証済み（コード）／重みは不明 |

### I.2 条件付き（ライセンス遵守と同梱分離が必須）

| 資産 | 条件 | 扱い |
|---|---|---|
| **NDLOCR-Lite**（コード・モデル） | CC BY 4.0＋**DINOv3 License**（モデル使用時）。モデルはクレートに同梱せず、研究ハーネスの任意評価器として外部取得。DINOv3 のライセンス文書同梱・帰属表示等を遵守 | 評価目的のみ可（商用可否は DINOv3 条項次第。法的確認は別途） |
| **PaddleOCR / Tesseract** | Apache-2.0（使用モデルごとに HF モデルカードのライセンスを確認）。評価器として研究ハーネス側のみ。重みは同梱しない | 任意の補助評価器として可 |
| **OFL 1.1 フォント**（Noto Sans/Serif JP、BIZ UD、M PLUS、Klee One 等） | 未改変で使用。フォントファイルを同梱する場合は著作権表示＋OFL 全文を同梱。RFN `Source` がある Noto Sans JP / Source Han は未改変使用または画像出力に限定 | 合成データ生成に可 |
| **IPAex / IPA フォント** | IPA フォントライセンス v1.0。フォントファイルを同梱する場合は未改変・名称変更なし・契約写し添付。改変・サブセット化・形式変換は派生プログラムの条件。生成画像はデジタルコンテンツとして利用可 | 生成画像の利用は可。OFL より条件が重いため、合成データ生成には OFL フォントを優先 |
| **Real-ESRGAN / BSRGAN の劣化コード・仕様** | BSD-3-Clause / Apache-2.0 の条件（著作権表示・ライセンス同梱）。重みは使わない | 劣化パイプラインの仕様参照・再実装に可 |
| **NAFNet / DocRes / DocDiff / SauvolaNet のコード** | MIT（NAFNet の BasicSR 部分は Apache-2.0）の条件。重み・学習データは使わない | アーキテクチャ・実装の参考に可（コードをコピーする場合はライセンス表示を保持） |
| **Synth-JDoc** | コード Apache-2.0、データ CC BY 4.0 | 参考。外部合成データをそのまま学習に使うかは別途オーナー判断（本プロジェクトの「自前生成」原則と整合確認） |

> **法的助言ではない**: 特にモデル重みがフォントの派生著作物に当たるか、DINOv3 License の商用条件、OFL の AI 条項の適用範囲は、公開前に法務・オーナー確認を行う。不明なものは採用しない側に倒す。

---

## J. 追加で必要な実測

1. **tract-onnx 0.23.11 / 0.23.12 のビルド検証（純 Rust 制約の再定義を含む）**
   - クリーンな macOS / Linux 環境で `cargo build --release` し、`tract-linalg` の `cc` ビルド依存が実際に必要か、C++ コンパイラや ONNX Runtime を要求しないかを確認する。
   - `cargo tree` で既定 feature に C/C++ クレートが入らないことを確認。AGENTS.md の「純 Rust」を「C/C++ ランタイム・ONNX Runtime 非依存（ビルドに C ツールチェーンを使用）」と明文化するか、rten を既定にするかをオーナー判断する。
   - 検証モデル: 候補 1 の最小 ONNX（Conv、depthwise Conv、Split/Mul、GlobalAveragePool、LayerNorm、ConvTranspose/PixelShuffle、Pad、Add、Resize）。
2. **演算子互換と数値一致の実測（tract / rten / burn-onnx）**
   - 同一 ONNX（opset 17、固定 shape と動的 shape の両方）を tract 0.23.11、rten 0.28.0、burn-onnx 0.22.0（Flex）で推論し、PyTorch/ONNX Runtime 参考値との最大絶対誤差、未対応演算子のエラー、ロード時間を表にする。
   - 特に rten の GroupNorm 非対応、rten の動的 Resize 不具合（issue #1199）、burn-onnx の `auto_pad=SAME_*`＋動的次元（issue #18）を再現確認する。
   - NAFNet-lite の設計で GroupNorm を避け LayerNorm / InstanceNorm にした場合の品質差も測る。
3. **CPU 推論時間・ピーク RSS の自前実測（最優先）**
   - 対象: Apple M1 8 コア 16GB（既存想定環境）、代表的な x86_64。150 DPI A4（約 1240×1754）と 300 DPI（約 2480×3508）。
   - 条件: `--release`、単一スレッド／複数スレッド、コールド／ウォーム、タイルサイズ（256×256 等）とオーバーラップ、モデル（width 16/24/32、U-Net/NAFNet-lite 候補）、量子化（f32 / int8 等）、前後処理・I/O 込み／モデルのみを区別。
   - 目標 2〜3 秒/頁に対する達成／未達を記録。PBI-16 の「0.30 秒/256 タイル、A4 換算 10.5 秒/頁」は解像度とハードウェア前提を明記した上で自前再計測する。**300 DPI では同じタイル単価でも約 4 倍のタイル数になる**点に注意。
4. **実データ（合成）での劣化アブレーション**
   - Real-ESRGAN 二次劣化＋sinc を原典・コード準拠で実装し（blur σ `[0.2,3]`、noise σ `[1,30]` の区別、resize 確率、ω_c、順序入替、USM nonzero 等）、sinc あり／なし同一 seed で、リンギング／オーバーシュート（例: エッジ近傍の強度プロファイル・overshoot 量）と OCR CER への影響を定量化する。原典は定性図のみなので、本プロジェクトの合成日本語ページで数値化する価値がある。
   - blur / JPEG / 低解像度 / ノイズの強度別に CER・字形トポロジー・ハルシネーション・保護指標を測る。日本語縦書き・低 DPI 用の劣化パラメータは一次知見が存在未確認のため、自前で範囲を設計し、held-out 劣化ファミリで検証する。
5. **1〜5M モデルの学習可能性と品質ゲート（PBI-23）**
   - 候補 1（NAFNet-lite / depthwise-separable U-Net）を合成 train split のみでゼロから学習（MPS 16GB で数時間〜数日以内）。
   - val で PBI-15 古典ベースラインと比較: CER/WER、字形トポロジー、ハルシネーション率（I/N・S/N 分離）、保護指標、PSNR/SSIM（補助）、CPU 速度。学習 seed のばらつきも記録。
   - 候補 2（領域限定）は oracle bbox と権利クリーン検出器（PaddleOCR 検出等）を比較。縦書き 90 度回転正規化の有無を比較。
   - 候補 3（SauvolaNet 型二値化 branch）は自前再学習し、テキストマスク・保護マスクとしての効果を測る。
6. **OCR 評価ハーネスの実装・校正**
   - NDLOCR-Lite（CC BY 4.0＋DINOv3 遵守）を任意評価器としてオフライン実行し、公式 F 値・手書き CER と自前 CER（NFKC・空白・改行等の正規化差）を併記して差を定量化する。
   - PaddleOCR（Apache-2.0、使用モデルカード確認）と Tesseract（Apache-2.0）の日本語・縦書き・低画質条件での自前 CER を測る。YomiToku は使わない。
   - CER 正規化の選択肢（NFKC 有無、空白・改行除去、長音・小書き・異体字、記号、分母正解長 vs max 長）を固定し、既存 `scripts/benchmark-ocr-release.py` の CER との差を小サンプルで確認する。
   - ハルシネーション指標の定義（I/N、S/N、(I+S)/N、行発火率、spurious addition）を小サンプルで検証し、既存の標準指標ではないことをドキュメントに明記する。
7. **合成データ生成の決定論性・ライセンス監査**
   - OFL フォントの版・SHA-256・OFL.txt を固定し、同一 seed・同一環境での PNG/PDF/JSON の完全一致を確認。プラットフォーム差（Pillow/FreeType 版、ラスタライズ）の影響を測定。
   - 縦書き・ルビ・濁点・小書き・異体字・色文字・保護領域のメタデータ整合性と、フォントファイルをデータセット本体に混入させないライセンス監査を実行する。
   - 生成画像・メタデータにフォント由来のライセンスが継承されない設計（画像出力のみ）を、配布物の実ファイル構成で確認する。
8. **外部検出器・評価器のライセンス実務確認**
   - PaddleOCR 検出モデルの HF モデルカードのライセンス、NDLOCR-Lite 同梱モデルの DINOv3 条件（研究成果公表時の言及・ライセンス文書同梱等）を、実際に使用するモデル・配布形態ごとに確認する。
   - 重みをクレート・モデルストア・研究ハーネスのどこに置くかを分離し、再配布物にライセンスファイルを同梱する運用を決める。

---

## K. PBI への反映メモ（PBI-28 受け入れ基準）

| PBI | 反映すべき点 | 根拠 |
|---|---|---|
| **PBI-21**（合成ベンチマーク生成器・ライセンス台帳） | ・フォントは **OFL 1.1 の未改変フォント**（BIZ UDPGothic/UDPMincho、Noto Serif JP、Noto Sans JP、M PLUS、Klee One 等）を固定 URL・SHA-256・OFL.txt 付きで採用候補にする。Noto Sans JP の Google Fonts 版 OFL.txt には RFN `Source` があるため、取得元のライセンスファイルをそのまま同梱し、フォントを改変・サブセット再配布しない。<br>・IPAex は OFL ではないため、使うなら IPA フォントライセンス v1.0 を別条項として台帳に記録し、未改変・契約写し添付を守る。合成データ生成には OFL を優先。<br>・生成画像・データセット本体は Apache-2.0 / CC BY 4.0 で配布可能という整理（フォントファイル本体は別ライセンスで分離）。<br>・外部実データ（NDL/CODH）はライセンスが許容的でも学習・評価に組み込まない（参考のみ）。NDLOCR-Lite のモデルはデータ生成ではなく評価用。 | D1〜D7 |
| **PBI-22**（評価ハーネス） | ・評価 OCR 候補は **NDLOCR-Lite**（CC BY 4.0＋DINOv3 遵守、任意）、PaddleOCR（Apache-2.0、モデルカード確認要）、Tesseract（Apache-2.0）。**YomiToku は非商用＋競合モデル利用禁止のため除外**。<br>・CER は「NFKC 有無、空白・改行、記号、長音・小書き・異体字、分母、集計、行対応」を README に固定。既存 `compute_cer` との差を明記。NDLOCR 公式 F 値・PaddleOCR accuracy を CER と混同しない。<br>・ハルシネーション率は標準指標ではなくプロジェクト定義。I/N・S/N・(I+S)/N・行発火率を分けて出力する。<br>・Zenn 記事は二次情報として扱い、NDLOCR-Lite の公式値は README/CSV の F 値・JaWildText CER を使う。piment 記事の数値帰属に注意。 | E1〜E8 |
| **PBI-29**（二次劣化・sinc） | ・Real-ESRGAN 二次劣化は原典 Sec. 4.1 と公式コードに準拠。**blur σ `[0.2,3]`/`[0.2,1.5]`、noise σ `[1,30]`/`[1,25]`** を混同しない。resize 確率、sinc 確率（blur 内 0.1、最終 0.8）、ω_c、2 段目 blur スキップ 0.2、JPEG `[30,95]`、順序 50/50、USM 等も記録。<br>・sinc は Real-ESRGAN 原典で「text and lines」への ringing/overshoot が定性図のみ。定量アブレーションは自前で実施する。<br>・BSRGAN は sinc なし・ランダムシャッフル型。arXiv は 2103.14006。DocDiff/DE-GAN は汎用劣化合成を持たない。Synth-JDoc は日本語縦書き合成の参考（外部合成データの採用は別途判断）。 | C1〜C7 |
| **PBI-30**（Text Prior / Stroke 補助損失） | ・TPGSR/TATT は推論時に TP 生成／TP Interpreter が必要で推論コストが増える（TPGSR N=1 で 0.91G→1.72G FLOPs）。**「学習時のみ・推論コスト不変」の先行例は Text Gestalt の SFM**（筆画レベル Transformer を合成データで自前事前学習し凍結注意マップを使用。テスト時は PSM のみ）と Nakaune skeleton loss（OCR 認識器不使用の骨格 loss）。<br>・Text Gestalt は英語中心・筆画ラベル必須・コード/重みライセンスなし。PBI-30 ではコード・重みを流用せず、**合成 train split のみで自前学習した小型認識器**と学習時限定損失を自前実装し、ONNX の形状・演算子・推論時間が補助損失あり／なしで同一であることをテストする。<br>・日本語 STISR の査読研究・ベンチマークは存在未確認。Rosso ブログは二次情報のみ。効果は未検証の仮説として扱う。 | B1〜B8 |
| **PBI-31**（領域限定・縦書き経路） | ・文書復元モデルの CPU 秒/頁の一次報告は存在未確認。領域限定＋古典／保護マスク併用は速度・保護の両面で合理的な仮説だが、実測が必要。<br>・縦書き回転正規化を裏付ける一次研究は存在未確認（日本語 STISR ベンチなし）。Synth-JDoc は縦書き日本語の合成と劣化（走査風＋Augraphy）の参考になるが、回転正規化の検証ではない。<br>・検出器はまず oracle bbox。外部検出器を使う場合は PaddleOCR 検出（Apache-2.0、モデルカード確認要）や NDLOCR-Lite（CC BY 4.0＋DINOv3）を研究ハーネス側の任意機能に限定。YomiToku は使わない。権利不明な検出器は使わず oracle のみで実施。 | C4, C5, E1〜E4, G3, G4 |
| **PBI-33**（推論バックエンド比較スパイク） | ・**tract-onnx 0.23.11 は実在**（最新は 0.23.12）。ただし `tract-linalg` がビルド時に `cc` で `.S`/`.c` をコンパイルするため、「純 Rust／ネイティブ依存なし」の定義を AGENTS.md と整合させる必要がある（C++ ランタイム・ONNX Runtime 非依存だが C ツールチェーンは必要）。<br>・比較候補は **tract-onnx、rten、burn-onnx（Flex）**。rten は厳密な純 Rust だが **GroupNorm 非対応**・動的 Resize 不具合報告あり（静的 shape・LayerNorm/InstanceNorm 前提）。burn-onnx はビルド時コード生成で静的 shape 寄り。candle-onnx は ConvTranspose/DepthToSpace/GroupNorm/LayerNorm/GAP/Einsum/Attention 等が不足し不適合。<br>・4 者同一条件の公開ベンチは存在未確認。PBI-33 で同一 ONNX・同一 CPU・同一スレッドの実測が必要。比較モデルは候補 1 の最小構成を使う。 | F1〜F5 |

> 上記は PBI ファイル自体を変更したものではない。実装前に各 PBI の Acceptance Criteria・技術的考慮事項へ反映するかをオーナー／実装担当が判断する。

---

## L. 未確認・存在未確認項目の一覧

| 項目 | 状態 | 補足 |
|---|---|---|
| **DualTSR** 公式コード・重み・学習データ | **存在未確認** | 論文は "will be released" のみ。非公式再現は LICENSE なし |
| **TOLA** 学習済み重み | **存在未確認** | コードは MIT。重みは学習で生成する仕様 |
| **TOLA** の AAAI 2027 採択 | **二次情報のみ** | 著者 README/BibTeX のみ |
| **DocPristine** コード・重み・DocACE-Synthetic | **存在未確認** | GitHub は README＋画像のみ、LICENSE なし。DocACE-Real は非商用申請制 |
| **TTPSR** コード・重み・データ配布 | **存在未確認** | SciOpen 論文本体のみ |
| **TADiSR** FTSR データセットの配布 | **存在未確認** | HF `TADiSR-Models` にデータなし。Real-CE は非商用 |
| **StyleSRN** の重み個別ライセンス、OpenReview/arXiv 版 | **不明 / 未確認** | コード Apache-2.0、重み Baidu |
| **MARCONet/++** の 182 フォントの個別ライセンス、`FontsType-V1.zip` 内容、MARCONet++ の TPAMI 巻号・DOI | **不明 / 未確認** | S-Lab License 1.0（非商用） |
| **DiffTSR** の重み個別ライセンス、CTR-TSR データ条件、LDM VAE / TransOCR ベース重み条件 | **不明 / 未確認** | コード Apache-2.0 |
| **DocRes** の重み個別ライセンス、学習データセット個別ライセンス | **不明 / 未確認** | コード MIT |
| **TextZoom** ライセンス | **未確認** | リポジトリに LICENSE なし |
| **MJSynth / Synth90k** ライセンス | **未確認** | 原ページに明示条項なし |
| **NDLOCR-Lite** 学習済みチェックポイントの個別ライセンス、NDL 配信サーバー上モデルのライセンス表示 | **未確認** | コード・同梱モデルは CC BY 4.0＋DINOv3 |
| **日本語 STISR** の査読付き研究・公開ベンチマーク | **存在未確認** | Rosso ブログ（二次情報のみ）以外は確認できず |
| **日本語文書の低 DPI スキャン劣化パラメータ・縦書き特有の劣化体系研究** | **存在未確認** | Synth-JDoc は合成と劣化の実用例 |
| **日本語文書での blur/JPEG 強度×OCR CER 掃引** | **存在未確認** | 圧縮 OCR 研究は抄録のみ（blur・解像度なし） |
| **1〜5M・同一解像度・文書特化 end-to-end 復元モデル** | **存在未確認** | SauvolaNet 40K（二値化）、DocDiff HRR 4.17M（部品）、NAFNet-C16（自然画像）のみ |
| **文書復元モデルの CPU 秒/頁（機種・スレッド・解像度・batch 付き）の一次報告** | **存在未確認** | GPU 時間・RPi5 の NAFNet-SIDD デノイズ事例のみ |
| **tract / rten / burn / candle の 4 者同一条件ベンチマーク** | **存在未確認** | 条件の異なる参考値のみ |
| **Tesseract の公式日本語 CER ベンチマーク** | **存在未確認** | 公式 README/tessdoc に数値なし |
| **PaddleOCR 公式「accuracy」の定義** | **未確認** | ドキュメントに数式記載なし。`RecMetric` に `acc` と `norm_edit_dis` が別途存在 |
| **字形ハルシネーション率の標準指標** | **存在未確認** | CER 内訳・SHC・KIE-HVQA 等の代理・専用ベンチはあるが、OCR/文書復元の標準単一指標は未確認 |
| **新聞特化型の公開日本語 OCR 学習データセット** | **存在未確認** | 近代雑誌データセットは別物 |
| **BEDSR-Net** の公式コード・重み・ライセンス・パラメータ数 | **未確認** | 非公式実装のみ |
| **OFL フォント由来の学習済み画像復元モデル重みの法的位置づけ** | **未確認（要法務確認）** | OFL/IPA とも明文規定なし。画像復元目的であることを明記し、法務確認を行う |
| **NDLOCR-Lite（DINOv3 License）の商用利用条件の最終判断** | **要法務確認** | 商用自体は禁止されていないが、再配布・謝辞・利用制限の条項確認が必要 |

---

## M. 参考: 調査で確認した主な「存在未確認」の扱い

- 公開前論文・未確認文献について、本レポートでは**存在を確認できなかったものを「存在未確認」**と明記した。指定 9 文献（DualTSR、TOLA、DocPristine、StyleSRN、TTPSR、DiffTSR、TADiSR、MARCONet/++、DocRes）はいずれも一次情報で実在を確認した。
- 一方、それらに付随する**コード・重み・データの一部**（DualTSR 公式実装、TOLA 重み、DocPristine のコード/重み/合成データ、TTPSR のコード、FTSR データ等）は存在未確認であり、論文の存在と混同しない。
- 二次情報（Zenn、note、ベンダーブログ、issue、ADR、GitHub 検索スニペット）は、その旨を明示し、一次情報による裏取りがない限り設計根拠・ライセンス判断の根拠にしない。
