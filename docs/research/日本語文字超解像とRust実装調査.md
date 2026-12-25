# **日本語文字優先の超解像Rustライブラリの現状と設計のための論文サーベイ**

> 注記: 本メモは受領した調査コメントであり、二次情報や未検証の記述を含む。論文の書誌・数値・ライセンスは [PBI-28](../../pbi/archive/2026-12-20-28-backlog-external-literature-license-survey.md) で一次情報により裏取りするまで、設計根拠として扱わない。

結論から述べると、2026年12月時点で調査したcrates.ioおよびGitHubの範囲では、**一般画像やイラストではなく「文字の可読性・字形忠実性」を最優先に設計された純Rust製の超解像ライブラリは確認できませんでした**。既存のRust製ツールは、従来のリサンプリング補間（fast\_image\_resizeやpic-scale等）か、Real-ESRGANなどの汎用AI超解像モデルの推論ラッパー、あるいは外部のPython環境に依存した文書変換パイプライン（superbook-pdf）に限られます1。  
したがって、文字優先・日本語最優先のRust超解像ライブラリを新規開発する方針は妥当です。近年の論文動向を踏まえると、汎用超解像（Real-ESRGAN等）は文字の細かな画数を欠落・誤生成しやすいという構造的限界を抱えています5。実用的なRustライブラリを構築するには、「文字構造・認識事前知識（Text Prior / Stroke Prior）を明示的に組み込んだ軽量ネットワーク」**を出発点とし、将来的には**「単一ステップ拡散（TOLA）」や「連続・離散統合Transformer（DualTSR）」をONNX Runtime（ort）やBurn等の推論バックエンド経由で統合する段階的なアーキテクチャが現実的です8。  
また、研究上の最大のボトルネックとして、**日本語に特化した実写LR-HRペアの標準ベンチマーク（英語におけるTextZoomや中国語におけるReal-CEに相当するもの）が見当たらない**点には注意が必要です13。開発時は、Real-ESRGANで確立された二次劣化モデル（sincフィルタ含む）とSIL Open Font License 1.1（OFL 1.1）の日本語フォントを組み合わせた合成データパイプラインを自前で構築し、NDLOCR-liteやYomiToku等の日本語OCRによるCER（文字誤り率）で定量評価する設計が不可欠となります16。

## **既存Rustエコシステムの現状と不足している領域**

現在Rustで利用できる画像拡大・超解像関連クレートおよびリポジトリを機能別に整理すると、以下のように分類できます。

| カテゴリ | 代表的なクレート / プロジェクト | 実装・推論方式 | 文字・日本語への適合性 |
| :---- | :---- | :---- | :---- |
| 従来型リサイズ（非AI） | fast\_image\_resize2, pic-scale1, oil-scale19, zenresize20 | SIMD（AVX2/NEON/WASM）によるLanczos3・Catmull-Rom補間 | 前処理・背景拡大・最終リサイズには最適だが、劣化した文字の復元は不可 |
| ドット絵特化 | xbrz-rs21 | ルールベース（xBRZ） | ドット絵のディテール保持向けであり、ボケのある日本語文字には不向き |
| 汎用AI超解像（推論） | rustupsacler3, rust\_upscaler22, super\_resolution\_upscaler23, mold-ai24 | ort（ONNX Runtime / DirectML / CUDA）でReal-ESRGAN / DAT / HAT等を実行 | タイル分割・バッチ推論の実装例として有用だが、文字専用モデルではない |
| 汎用AI超解像（純Rust/外部連携） | rusty\_sr25, waifu2x26, resup27, Upscalee28 | 純Rust学習・推論、またはrealesrgan-ncnn-vulkan呼び出し | rusty\_srはノイズ・JPEG劣化に弱いと明記25。イラスト・写真向け |
| 文書PDF変換（ハイブリッド） | superbook-pdf4 | Rust本体＋Python仮想環境（ai\_bridge）でRealESRGAN・YomiTokuを実行 | 日本語文書を明確な対象としているが、超解像本体は汎用RealESRGANかつPython依存4 |
| OCR・推論基盤（部品） | ocrs（rtenエンジン）29, ocrs-cjk30, ort9, burn8, candle31, tract31 | ONNX/RTen/WGPU/CUDA推論 | 自作ライブラリの土台として活用可能 |

Rustコミュニティでも日本語文書処理へのニーズは顕在化しており（superbook-pdfの存在4）、推論基盤も整いつつあります。ortはMicrosoft ONNX RuntimeのラッパーとしてCUDAやDirectML等のハードウェアアクセラレーションを扱えるほか、代替バックエンドとしてtractやCandleを選択する構成もドキュメント化されています9。一方、外部C++ランタイムへの依存を避けた純Rust構成を目指すなら、WGPU/CUDA対応でビルド時ONNXインポートを持つburn8、軽量・自己完結型のtract31、あるいはocrsで採用実績のあるrten9 が有力候補になります。

## **文字優先超解像（STISR・文書復元）の論文サーベイ**

Real-ESRGANなどの汎用盲目超解像（Blind SR）が文字で破綻しやすい理由は、自然画像の質感や高周波テクスチャを最適化する設計であるのに対し、文字超解像（Scene Text Image Super-Resolution: STISR）では「画数の保存」「字形の正しさ」「下流OCRの認識精度向上」が目標となるためです5。関連論文は設計思想から大きく4世代に整理できます。

| 手法（発表年・会議） | アプローチ・核となるアイデア | 損失関数・事前知識 | 規模・速度・ベンチマークの知見 | 日本語（漢字・仮名）適用上の含意 |
| :---- | :---- | :---- | :---- | :---- |
| TSRN（2020）36 | CNN-BiLSTMによる逐次残差ブロック＋エッジ認識モジュール | L2＋勾配プロファイル損失（L\_GP）38 | TextZoomデータセット（学習17,367 / 評価4,373ペア、16×64→32×128）を導入13 | 軽量でRust/CPU推論のMVPに適するが、複雑な漢字の画数復元力は限定的 |
| TPGSR（2021）12 | CRNNが出力する文字確率列（Text Prior: TP）をSR枝に反復注入（3段階） | 各段の重み λ1 \= 1/4, λ2 \= 1/4, λ3 \= 1/2 でSR損失＋TP損失12 | 文字認識器の確率予測で視覚復元を誘導する基本パラダイムを確立12 | 事前知識を「英語26文字＋数字」から「日本語文字集合」へ差し替える必要がある |
| Text Gestalt（2022, AAAI）15 | ゲシュタルト心理学に基づき文字を画（ストローク）単位に分解。PSM＋SFM | L\_PSM（L2）＋ λ\_SFM × L\_SFM（凍結認識器の注意マップL1）39 | SFMはプラグアンドプレイ。TPGSR併用でTextZoom平均精度が51.8%→52.9%へ向上15 | 論文中で漢字の分解にも言及39。複雑な漢字の潰れ対策として推論時コスト増なしで効く |
| TATT（2022, CVPR）38 | 空間変形（回転・湾曲）に頑健なGlobal Text Attention（TP Interpreter） | Text Structure Consistency（TSC）損失を追加38 | TextZoom 2× SRで52.6%達成（Pixel-Shuffleは46.2%）。TSC損失でTSRNが+4.3%、TATTが+1.0%向上38 | 看板や縦書き・斜め撮り文書の日本語に有効 |
| C3-STISR（2022, IJCAI）43 | 視覚・言語・文字事前知識（合成プロトタイプ含む）の3つの手がかりを統合6 | マルチモーダル誘導による認識・忠実性向上43 | TextZoomで従来手法を上回る性能を報告43 | 合成フォントのプロトタイプを使う発想は日本語と好相性 |
| MARCONet / \++（2023 CVPR / 2025）46 | StyleGANの定数入力を文字別コードブック（M \= 6,736、各1×1×512）に置換46 | 分類インデックス・スタイルw・BBoxを予測し、s ∈ {32, 64}で構造事前知識を注入＋L1制約46 | 簡体字・英数字で高い画数忠実性を実現。不規則レイアウト対応を++で強化46 | 著者は他言語への拡張を明言47。日本語文字セット用にコードブック再設計すれば強力 |
| StyleSRN（2025, ICCV）48 | 認識確率だけでなく、文字の「スタイル一貫性」を埋め込む | L2 \+ α×L\_TP \+ β×L\_style（CRNN 5層のGram行列MSE、α \= 0.5, β \= 1.0）48 | TextZoomでSSIMを維持しつつ認識精度を改善49 | 明朝・ゴシックなど多様な日本語フォントのスタイル保持に有用 |
| TTPSR（2025）45 | 非誘導SR（NGSR）→TP抽出→誘導SR（GSR）の2段階設計45 | α1×L\_TP \+ α2×L\_TSC \+ L\_SR45 | 劣化したLRから直接OCRすると事前知識を誤る問題を緩和45 | 極端な低解像度での誤字ハルシネーション抑制に有効 |
| DiffTSR（2024, CVPR）7 | Image Diffusion（IDM）とText Diffusion（TDM）をMoMモジュールで全ステップ結合7 | 連続画像拡散＋離散文字拡散の協調最適化7 | 複雑漢字に強いが1.23Bパラメータ・×4推論13.3秒と極めて重い10 | ライブラリ組み込みにはそのままでは過大 |
| TADiSR（2025）5 | 画像全体を1パス処理し、SR画像と文字セグメンテーションマスクを同時生成（LoRA）5 | テキスト認識クロスアテンション＋共同デコーダ。FTSRデータセットを提案5 | 外部OCR・切り抜き・合成を不要化。一方、極度劣化・極小文字は課題と指摘5 | 「1パスでページ全体を処理する」API設計の重要リファレンス |
| DualTSR（2026）10 | 単一マルチモーダルTransformerで連続Flow Matching（画像）と離散拡散（OCR）を統合6 | 外部OCR不要。各層で画像・文字表現を深層融合6 | Real-CE ×4でDiffTSR比ACC \+12.78pt、パラメータ1.23B→203M（6.1分の1）、推論13.3秒→132ms（約101倍高速）10 | 2026年時点のGPU向け有力アーキテクチャ候補 |
| TOLA（2026）11 | 学習済みDiffTSRを1ステップ拡散へ適応（信頼度重み付きTransOCR-MoM）11 | ノイズ→クリーン変換後の潜在空間補正11 | 200ステップDiffTSR比でPSNR \+4.2137 dB、FID −12.2271、推論9.9548秒→0.1319秒（75.5倍高速）11 | 拡散モデルの推論コストを実用域まで縮めるアプローチ |

シーンテキスト（看板・ロゴ等）だけでなく**スキャン文書・PDF全体の復元**を視野に入れるなら、複数の文書劣化タスクを統合した**DocRes**（CVPR 2024）54 と、その後継系にあたる**DocPristine**（2026年11月公開プレプリント）55 も参考になります。DocPristineはRestormerをバックボーンとし、凍結された文書特化ビジュアルエンコーダ（WeVisDoc-4BやMonkeyOCRv2-B等）から局所的な文字コンテンツ誘導を得ることで、DocACE-Real上でDocRes比PSNR \+3.42 dB・SSIM \+0.0603の改善と、下流パーサースコアの78.61→83.66への向上を報告しています55。

## **日本語ターゲット特有の課題：データセット・ライセンス・評価**

日本語文字を最優先とする場合、英語・中国語研究の成果をそのまま流用できない3つの実務的ハードルがあります。

### **標準データセットの欠落と合成データ設計**

TextZoomは英語データセットであり、画数が多い漢字を含みません13。中国語・英語の実写ペアである**Real-CE**（ICCV 2023）は構造の複雑さという点で日本語に最も近い既存ベンチマークですが（再アノテーションされた評価用サブセットの例では学習337ペア・評価188ペアと規模は大きくない）14、ひらがな・カタカナ・日本固有の漢字字体・縦書きレイアウトは網羅されません。  
そのため、学習データの主力は**合成LR-HRペア生成**になります。単純なバイキュービック縮小ではなく、Real-ESRGANで確立された二次劣化パイプラインを取り入れるのが有効です17。具体的には、ガウシアン（確率0.7）・一般化ガウシアン（0.15）・プラトー型（0.15）のぼかし、ランダムリサイズ、ガウシアンノイズ（σ \= 1–30、第2段は1–25）およびポアソンノイズ（スケール0.05–3、第2段は0.05–2.5）、JPEG圧縮（品質30–95）を2回連続で適用し、実世界の複合劣化をカバーします17。  
さらに重要なのが**sincフィルタの導入**です。Real-ESRGANのアブレーション研究では、学習時にsincフィルタを用いないと、**特に文字や線の周辺でリンギング（二重の輪郭）やオーバーシュート（白縁）が増幅される**ことが示されています17。JPEG圧縮との適用順をランダムに入れ替えて最終段に含めるのが定石です58。また、TADiSRが採用したFTSRデータセットと同様に、背景画像へテキストを重畳しつつ正解のテキストセグメンテーションマスクを自動生成しておくと、将来的に1パス全画像SRや領域加重損失へ拡張しやすくなります5。

### **日本語フォントのライセンス選定**

合成データの生成やコードブック作成に使うフォントは、再配布・商用利用の法的リスクが低いSIL Open Font License 1.1（OFL 1.1）に準拠した書体を軸に選定します59。**Noto Sans JP** および **BIZ UDPGothic** はOFL 1.1の下で提供されており18、**IPAexゴシック** も日本語の代表的なオープンフォントです61。OFL 1.1自体はフォントソフトウェアの自由な利用・改変・再配布を許可していますが、派生フォント名に関する制約（Reserved Font Name）や、AI関連での利用・配布条件については、公開前に各フォント個別のライセンス条項を確認してください59。

### **日本語下流OCRによる評価指標の選定**

STISRの主指標はPSNR/SSIMだけでなく認識精度（ACC / NED / CER）です10。日本語の場合、評価器（OCRエンジン）自体のドメイン適性差が大きいため、単一のOCRで評価すると見かけのスコアが歪みます。以下は国内技術記事等のコミュニティ評価に基づく参考値です（査読付き標準ベンチマークではない点に留意してください）。

| 日本語OCRエンジン | 現代文書ベンチマーク（Zenn記事） | 縦書き・古典籍スコア（↑、別記事） | 特徴・評価器としての位置付け |
| :---- | :---- | :---- | :---- |
| NDLOCR-lite | 全体CER 40.22% / BBox F1 0.58 / 1.28秒（76.66 MiB）、Recognizer単体CER 12.08%（2.52秒）16 | 0.9365 | 軽量・高速で、縦書きや古典籍資料にも強い16 |
| YomiToku | 全体CER 22.05% / BBox F1 0.81 / 12.44秒（248.37 MiB）、Recognizer単体CER 12.27%（10.84秒）16 | — | 日本語文書レイアウト検出・認識のバランスが良い16 |
| PaddleOCR | 全体CER 52.20% / BBox F1 0.65 / 26.94秒（361.13 MiB）。別記事のシナリオ別評価では印刷0.012・低画質0.108・縦書き0.008・総合0.12416 | 0.1565 | 条件・ドメイン依存が大きい。印刷横書きの補助指標向き |
| Tesseract | 別記事のシナリオ別評価で総合CER 0.274（印刷0.043・低画質0.168・手書き0.672・縦書き0.042）67 | 0.0765 | 劣化画像・縦書きでのベースライン比較に留めるのが妥当65 |

複数条件（横書き印刷、縦書き、低DPIスキャン、スクリーンショットの圧縮文字）と複数OCR（例：NDLOCR-lite＋YomiToku）を併用した回帰テストセットを初期段階で用意すると、損失関数のチューニングが安定します。

## **自作Rustライブラリの推奨設計と開発ロードマップ**

最初から1億パラメータ超の拡散モデルを純Rustで実装しようとすると開発負荷が過大になります。「推論ライブラリ（Rust）と学習基盤（Python/PyTorch）の責務分離」を前提に、推論基盤を選定したうえで3フェーズで進める設計を推奨します。

### **推論基盤と周辺クレート構成**

| レイヤー | 推奨クレート | 役割と選定理由 |
| :---- | :---- | :---- |
| 画像I/O・基本処理 | image68, fast\_image\_resize2, pic-scale1 | 画像デコード／エンコード、タイル分割・オーバーラップ合成、背景拡大・最終リサイズ（SIMD高速化） |
| 古典的画像処理（任意） | seiza-imgproc69 | ぼかし・Cannyエッジ検出・二値化・モルフォロジー・輪郭抽出などOpenCV互換の純Rust前処理 |
| 推論バックエンド（標準） | ort3 | ONNX Runtimeラッパー。CUDA/DirectML/CPUでの成熟度が高く、rustupsacler等のバッチ化タイル推論パターンを流用可能 |
| 推論バックエンド（純Rust） | tract31, burn8, rten29 | C++ランタイム非依存の構成向け。小型CPU推論はtract、WGPU/CUDA利用時はburn、OCR連携はrtenが候補 |

推論バックエンドは抽象トレイトで切り替え可能にしておき、全画像1パス型モデル（Phase 3以降）が完成するまでは、ocrs / rten と同様に軽量テキスト検出器をRust側に組み込み29、検出した文字矩形のみをバッチ化して超解像し、元の座標へフェザー合成するハイブリッドパイプラインが最も省メモリかつ高速です。

### **段階的モデル選定ロードマップ**

> 1. **Phase 1（MVP）：軽量STISR＋ストローク/スタイル損失（ONNX推論）** — まずはTATT/TSRN系またはStyleSRN系の軽量CNN＋Transformerモデルを、Text GestaltのSFM（画単位注意マップ損失）およびReal-ESRGAN二次劣化＋sincフィルタで合成した日本語データ上で学習します17。SFMとStyle Lossはいずれも**学習時の損失関数としてのみ機能し、推論時のモデルサイズやレイテンシを増やさない**点が大きな利点です15。まずは2×または4×固定倍率で、クロップ済み日本語画像に対してReal-ESRGANを上回るCER改善を検証します。  
> 2. **Phase 2（実用化）：領域検出＋バッチタイル処理のフルイメージ対応** — Phase 1モデルをRust側で「文字領域検出 → アスペクト比に応じた動的パディング／バッチ化 → 文字SR → 背景リサイズ（pic-scale等）→ シームレス合成」のパイプラインに組み込みます1。並行して、縦書き文字への対応（設計案として入力の90度回転正規化→SR→逆回転）、CLI/ライブラリAPI整備、NDLOCR-lite等を使った自動評価ハーネスを確立します16。  
> 3. **Phase 3（SOTA統合）：日本語コードブックまたは1ステップ拡散/Flow Matching** — 極端な低解像度での画数復元を狙う場合、上位モードとして2つの候補を追加します。1つはJIS水準漢字＋ひらがな・カタカナ・英数字を収録した**MARCONet++型の文字コードブック**46、もう1つは外部OCRなしで画像復元と文字認識を統合した**DualTSR型（約203Mパラメータ）や、拡散を1ステップ化したTOLA型**です10。いずれもGPU推論（ortのCUDA/DirectMLまたはburnのWGPU）を前提とした高品質モードとして提供するのが合理的です22。

この段階的なアプローチを取れば、初期段階から軽量で配布しやすいRustライブラリとしての実用性を確保しつつ、日本語特有の「画数の潰れ・字形の化け・縦書き」という根本課題に対して最新の論文知見を無駄なく組み込むことができます。

#### **引用文献**

> 1. pic-scale \- crates.io: Rust Package Registry, [https\://crates.io/crates/pic-scale](https://crates.io/crates/pic-scale)  
> 2. fast\_image\_resize \- crates.io: Rust Package Registry, [https\://crates.io/crates/fast\_image\_resize/2.7.3](https://crates.io/crates/fast_image_resize/2.7.3)  
> 3. GitHub \- 5usu/rustupsacler, [https\://github.com/5usu/rustupsacler](https://github.com/5usu/rustupsacler)  
> 4. superbook-pdf \- crates.io: Rust Package Registry, [https\://crates.io/crates/superbook-pdf](https://crates.io/crates/superbook-pdf)  
> 5. Text-Aware Real-World Image Super-Resolution via Diffusion Model, [https\://arxiv.org/html/2506.04641v1](https://arxiv.org/html/2506.04641v1)  
> 6. DualTSR: Unified Dual-Diffusion Transformer forScene Text Image, [https\://arxiv.org/html/2603.14207v1](https://arxiv.org/html/2603.14207v1)  
> 7. Diffusion-based Blind Text Image Super-Resolution, [https\://openaccess.thecvf.com/content/CVPR2024/papers/Zhang\_Diffusion-based\_Blind\_Text\_Image\_Super-Resolution\_CVPR\_2024\_paper.pdf](https://openaccess.thecvf.com/content/CVPR2024/papers/Zhang_Diffusion-based_Blind_Text_Image_Super-Resolution_CVPR_2024_paper.pdf)  
> 8. GitHub \- tracel-ai/burn: Burn is a next generation tensor library and, [https\://github.com/tracel-ai/burn](https://github.com/tracel-ai/burn)  
> 9. The RTen machine learning runtime \- a 2024 retrospective, [https\://robertknight.me.uk/posts/rten-2024/](https://robertknight.me.uk/posts/rten-2024/)  
> 10. Coupled Continuous–Discrete Generation for Scene Text Image, [https\://arxiv.org/html/2608.04525v1](https://arxiv.org/html/2608.04525v1)  
> 11. TOLA: Text-aware One-Step Latent Adaptationfor Diffusion-based, [https\://arxiv.org/html/2609.29240v1](https://arxiv.org/html/2609.29240v1)  
> 12. Text Prior Guided Scene Text Image Super-resolution \- arXiv, [https\://arxiv.org/html/2106.15368v2](https://arxiv.org/html/2106.15368v2)  
> 13. Efficient Scene Text Image Super-resolution with Semantic Guidance, [https\://arxiv.org/html/2403.13330v1](https://arxiv.org/html/2403.13330v1)  
> 14. A Benchmark for Chinese-English Scene Text Image Super-resolution, [https\://arxiv.org/abs/2308.03262](https://arxiv.org/abs/2308.03262)  
> 15. (PDF) Text Gestalt: Stroke-Aware Scene Text Image Super-resolution, [https\://www\.researchgate.net/publication/361742197\_Text\_Gestalt\_Stroke-Aware\_Scene\_Text\_Image\_Super-resolution](https://www.researchgate.net/publication/361742197_Text_Gestalt_Stroke-Aware_Scene_Text_Image_Super-resolution)  
> 16. 日本語OCRモデルを比較 ー 速度・性能・メモリから最適解を探る, [https\://zenn.dev/acompany/articles/ddf8677f09e252](https://zenn.dev/acompany/articles/ddf8677f09e252)  
> 17. Training Real-World Blind Super-Resolution with Pure Synthetic Data, [https\://arxiv.org/html/2107.10833v2](https://arxiv.org/html/2107.10833v2)  
> 18. ライセンスLicenses \- Deco は iPhone アプリで, [https\://mydecoapp.com/licenses.html?from=settings](https://mydecoapp.com/licenses.html?from=settings)  
> 19. oil-scale \- crates.io: Rust Package Registry, [https\://crates.io/crates/oil-scale](https://crates.io/crates/oil-scale)  
> 20. resize \- Keywords \- crates.io: Rust Package Registry, [https\://crates.io/keywords/resize?page=6\&sort=new](https://crates.io/keywords/resize?page=6&sort=new)  
> 21. xbrz-rs \- crates.io: Rust Package Registry, [https\://crates.io/crates/xbrz-rs](https://crates.io/crates/xbrz-rs)  
> 22. kirinonakar/rust\_upscaler: image upscaler \- GitHub, [https\://github.com/kirinonakar/rust\_upscaler](https://github.com/kirinonakar/rust_upscaler)  
> 23. A rust super-resolution image upscaler · GitHub \- sorainnosia, [https\://github.com/sorainnosia/super\_resolution\_upscaler](https://github.com/sorainnosia/super_resolution_upscaler)  
> 24. mold-ai \- crates.io: Rust Package Registry, [https\://crates.io/crates/mold-ai](https://crates.io/crates/mold-ai)  
> 25. millardjn/rusty\_sr: Deep learning superresolution in pure rust \- GitHub, [https\://github.com/millardjn/rusty\_sr](https://github.com/millardjn/rusty_sr)  
> 26. Waifu2X — Rust library // Lib.rs, [https\://lib.rs/crates/waifu2x](https://lib.rs/crates/waifu2x)  
> 27. resup \- crates.io: Rust Package Registry, [https\://crates.io/crates/resup/0.3.0](https://crates.io/crates/resup/0.3.0)  
> 28. GitHub \- ChamathDilshanC/Upscalee: Right-click any image in, [https\://github.com/ChamathDilshanC/Upscalee](https://github.com/ChamathDilshanC/Upscalee)  
> 29. ocrs \- crates.io: Rust Package Registry, [https\://crates.io/crates/ocrs/0.2.1](https://crates.io/crates/ocrs/0.2.1)  
> 30. GitHub \- kent-tokyo/ocrs-cjk: Rust OCR library and CLI tool, [https\://github.com/kent-tokyo/ocrs-cjk](https://github.com/kent-tokyo/ocrs-cjk)  
> 31. Neural Networks and Deep Learning \- The Rust How-to Book, [https\://john-cd.com/rust\_howto/other/machine-learning/deep\_learning.html](https://john-cd.com/rust_howto/other/machine-learning/deep_learning.html)  
> 32. ort-candle \- Lib.rs, [https\://lib.rs/crates/ort-candle](https://lib.rs/crates/ort-candle)  
> 33. MONAI Spleen CT Segmentation: open weights, personal hardware, [https\://editorialia.com/2026/12/04/monai-spleen-ct-segmentation-open-weights-personal-hardware-and-the-limits-of-rust-inference/](https://editorialia.com/2026/12/04/monai-spleen-ct-segmentation-open-weights-personal-hardware-and-the-limits-of-rust-inference/)  
> 34. build-time ONNX import that generates plain Rust model code \- Reddit, [https\://www\.reddit.com/r/rust/comments/1tdx4wq/burn\_onnx\_0210\_buildtime\_onnx\_import\_that/](https://www.reddit.com/r/rust/comments/1tdx4wq/burn_onnx_0210_buildtime_onnx_import_that/)  
> 35. WASMでOCR使ってみた \- Zenn, [https\://zenn.dev/smartshopping/articles/154b7bc066df15](https://zenn.dev/smartshopping/articles/154b7bc066df15)  
> 36. A Novel Scene Text Image Super-Resolution Approach, [https\://www\.researchgate.net/publication/396585126\_A\_Novel\_Scene\_Text\_Image\_Super-Resolution\_Approach](https://www.researchgate.net/publication/396585126_A_Novel_Scene_Text_Image_Super-Resolution_Approach)  
> 37. A Text Attention Network for Spatial Deformation Robust Scene Text, [https\://www\.researchgate.net/publication/359693786\_A\_Text\_Attention\_Network\_for\_Spatial\_Deformation\_Robust\_Scene\_Text\_Image\_Super-resolution](https://www.researchgate.net/publication/359693786_A_Text_Attention_Network_for_Spatial_Deformation_Robust_Scene_Text_Image_Super-resolution)  
> 38. A Text Attention Network for Spatial Deformation Robust Scene Text, [https\://arxiv.org/html/2203.09388v2](https://arxiv.org/html/2203.09388v2)  
> 39. Text Gestalt: Stroke-Aware Scene Text Image Super-Resolution \- arXiv, [https\://arxiv.org/html/2112.08171v1](https://arxiv.org/html/2112.08171v1)  
> 40. Text Gestalt: Stroke-Aware Scene Text Image Super-resolution, [https\://cdn.aaai.org/ojs/19904/19904-13-23917-1-2-20220628.pdf](https://cdn.aaai.org/ojs/19904/19904-13-23917-1-2-20220628.pdf)  
> 41. Text Gestalt: Stroke-Aware Scene Text Image Super-Resolution, [https\://liner.com/review/text-gestalt-strokeaware-scene-text-image-superresolution](https://liner.com/review/text-gestalt-strokeaware-scene-text-image-superresolution)  
> 42. mjq11302010044/TATT: A Text Attention Network for Spatial, [https\://github.com/mjq11302010044/TATT](https://github.com/mjq11302010044/TATT)  
> 43. C3-STISR: Scene Text Image Super-resolution with Triple Clues, [https\://ijcai.org/proceedings/2022/238](https://ijcai.org/proceedings/2022/238)  
> 44. Scene Text Image Super-Resolution with Visual Text Cues Transfer, [https\://www\.computer.org/csdl/proceedings-article/icme/2025/11209851/2beBwMGzc7m](https://www.computer.org/csdl/proceedings-article/icme/2025/11209851/2beBwMGzc7m)  
> 45. Leveraging text semantics for enhanced scene text image super, [https\://www\.sciopen.com/article/10.23919/ICN.2025.0009](https://www.sciopen.com/article/10.23919/ICN.2025.0009)  
> 46. Enhanced Generative Structure Prior for Chinese Text Image Super, [https\://arxiv.org/html/2508.07537v1](https://arxiv.org/html/2508.07537v1)  
> 47. Learning Generative Structure Prior for Blind Text Image Super, [https\://openaccess.thecvf.com/content/CVPR2023/papers/Li\_Learning\_Generative\_Structure\_Prior\_for\_Blind\_Text\_Image\_Super-Resolution\_CVPR\_2023\_paper.pdf](https://openaccess.thecvf.com/content/CVPR2023/papers/Li_Learning_Generative_Structure_Prior_for_Blind_Text_Image_Super-Resolution_CVPR_2023_paper.pdf)  
> 48. Scene Text Image Super-Resolution with Text Style Embedding, [https\://openaccess.thecvf.com/content/ICCV2025/papers/Yuan\_StyleSRN\_Scene\_Text\_Image\_Super-Resolution\_with\_Text\_Style\_Embedding\_ICCV\_2025\_paper.pdf](https://openaccess.thecvf.com/content/ICCV2025/papers/Yuan_StyleSRN_Scene_Text_Image_Super-Resolution_with_Text_Style_Embedding_ICCV_2025_paper.pdf)  
> 49. StyleSRN: Scene Text Image Super-Resolution with Text Style, [https\://hyper.ai/en/papers/iccv\_\_2025\_\_Yuan\_StyleSRN\_Scene\_Text\_Image\_Super-Resolution\_with\_Text\_Style\_Embedding\_ICCV\_2025\_paper](https://hyper.ai/en/papers/iccv__2025__Yuan_StyleSRN_Scene_Text_Image_Super-Resolution_with_Text_Style_Embedding_ICCV_2025_paper)  
> 50. Coupled Continuous-Discrete Generation for Scene Text Image, [https\://arxiv.org/abs/2608.04525](https://arxiv.org/abs/2608.04525)  
> 51. Text-Aware Image Super-Resolution Needs Reasoning \- OpenReview, [https\://openreview.net/pdf/971a19f834133edf32d59db854aeaf2c27e0f2bc.pdf](https://openreview.net/pdf/971a19f834133edf32d59db854aeaf2c27e0f2bc.pdf)  
> 52. グリフ構造ガイダンスを用いた二段階シーンテキスト画像超解像, [https\://hyper.ai/ja/papers/cvpr\_\_2026\_\_Luo\_Restore\_Text\_First\_Enhance\_Image\_Later\_Two-Stage\_Scene\_Text\_Image\_CVPR\_2026\_paper](https://hyper.ai/ja/papers/cvpr__2026__Luo_Restore_Text_First_Enhance_Image_Later_Two-Stage_Scene_Text_Image_CVPR_2026_paper)  
> 53. Two-Stage Scene Text Image Super-Resolution with Glyph Structure, [https\://arxiv.org/html/2510.21590v1](https://arxiv.org/html/2510.21590v1)  
> 54. DocRes: A Generalist Model Toward Unifying Document Image, [https\://arxiv.org/abs/2405.04408](https://arxiv.org/abs/2405.04408)  
> 55. DocPristine: Content-Aware Document Appearance Enhancement, [https\://arxiv.org/html/2611.32176v1](https://arxiv.org/html/2611.32176v1)  
> 56. A Benchmark for Chinese-English Scene Text Image Super-resolution, [https\://www4.comp.polyu.edu.hk/\~cslzhang/paper/Real\_CE\_ICCV23.pdf](https://www4.comp.polyu.edu.hk/~cslzhang/paper/Real_CE_ICCV23.pdf)  
> 57. Two-Stage Scene Text Image Super-Resolution with Glyph Structure, [https\://arxiv.org/html/2510.21590v3](https://arxiv.org/html/2510.21590v3)  
> 58. 41: Real-ESRGAN Explained \- Casual GAN Papers, [https\://www\.casualganpapers.com/synthetic-data-real-world-blind-super-resolution/Real-ESRGAN-explained.html](https://www.casualganpapers.com/synthetic-data-real-world-blind-super-resolution/Real-ESRGAN-explained.html)  
> 59. Open Source Licenses 101: SIL Open Font License (OFL) \- FOSSA, [https\://fossa.com/blog/open-source-licenses-101-sil-open-font-license-ofl/](https://fossa.com/blog/open-source-licenses-101-sil-open-font-license-ofl/)  
> 60. SIL Open Font License Overview \| PDF \| Software \| Copyright \- Scribd, [https\://www\.scribd.com/document/894299070/Ofl](https://www.scribd.com/document/894299070/Ofl)  
> 61. 「ヒラギノ角ゴ」に似ているおすすめ日本語フリーフォント, [https\://goodfreefonts.com/5574/](https://goodfreefonts.com/5574/)  
> 62. OFL-FAQ \- SIL Open Font License, [https\://openfontlicense.org/ofl-faq/](https://openfontlicense.org/ofl-faq/)  
> 63. Built with Meta Llama 3 \- Fen Research, [https\://www\.fenresearch.com/third\_party\_licenses](https://www.fenresearch.com/third_party_licenses)  
> 64. Scene Text Image Super-resolution based on Text-conditional, [https\://arxiv.org/html/2311.09759v2](https://arxiv.org/html/2311.09759v2)  
> 65. 日本語対応オープンソースOCRの比較 その３ \- Zenn, [https\://zenn.dev/piment/articles/53710c5f3ed756](https://zenn.dev/piment/articles/53710c5f3ed756)  
> 66. 国会図書館が古典籍資料からテキスト抽出する軽量OCRツールを, [https\://forest.watch.impress.co.jp/docs/news/1642941.html](https://forest.watch.impress.co.jp/docs/news/1642941.html)  
> 67. AI OCR精度比較：PaddleOCR vs Tesseract vs Gemini（実測データ, [https\://ocrjp.com/blog/ocr-accuracy-benchmark](https://ocrjp.com/blog/ocr-accuracy-benchmark)  
> 68. Images \- Categories \- crates.io: Rust Package Registry, [https\://crates.io/categories/multimedia::images](https://crates.io/categories/multimedia::images)  
> 69. image-processing \- Keywords \- crates.io: Rust Package Registry, [https\://crates.io/keywords/image-processing](https://crates.io/keywords/image-processing)