# 文書復元パイプラインの性能改善技術調査（2027-01-02）

対象は `doc-restoration` の純 Rust CPU パイプライン（約 1240x1754 の f32 グレースケール/カラープレーン、Apple Silicon 8 論理コア、stable Rust 1.80 以上、C/C++ 依存なし、既定ビルドは純 Rust）。PBI-46 の計測で wall 時間の約 50% が dilate / box_blur、残りが analysis / mask / despeckle / 点演算へ分散していることを前提に、外部の一次資料と実装例を調査し、このリポジトリで実測して採否を決めた。

## 1. 調査した技術領域と要点

### 1.1 stable Rust での SIMD とビット厳密性

- `std::simd`（portable_simd）は Rust 1.80 では nightly 専用で、2026 年時点でも stable ではない。stable で使えるのは `std::arch` の intrinsic と `#[target_feature]`。
  - https://doc.rust-lang.org/1.80.0/std/simd/index.html
  - https://github.com/rust-lang/rust/issues/86656
  - https://doc.rust-lang.org/stable/std/arch/
- aarch64 では NEON が baseline のため実行時検出不要。x86_64 は SSE2 が baseline で、AVX2/FMA は `is_x86_feature_detected!` でディスパッチする。Apple Silicon に SVE はない。
- f32 の加算順序を変える再結合（Kogge-Stone / Hillis-Steele の in-register prefix scan、FMA 縮約、`/` から逆数乗算への置換）は、たとえ精度誤差が小さくても既存出力の SHA-256 を変える。出力一致を守るなら、並列化の軸は「独立した行または列」に限る。
- http://www.ipol.im/pub/art/2014/57/article.pdf は f32 integral image を 200 万画素規模で使うと ULP レベルの破綻が起きると警告している。f64 integral image も既存の f32 sliding とはビット一致しない。
- 参考: NEON の整数 prefix sum（2026）は 2.3 倍程度を報告するが、加算順序を変えるため本パイプラインの bit-exact 契約には使えない。
  - https://lemire.me/blog/2026/03/08/prefix-sums-at-tens-of-gigabytes-per-second-with-arm-neon/
  - https://en.algorithmica.org/hpc/algorithms/prefix/

### 1.2 box blur（分離型・O(1)）

- 既存実装は水平 prefix sum + 垂直 sliding window。水平は行ごとに直列の FP 依存チェーン（`prefix[x+1] = prefix[x] + v`）で、LLVM は FADD の再結合をしないためベクトル化しない。垂直は列方向の独立な加減算で、x 最内ループは自動ベクトル化される。
- ビット一致を保つ改善は「4 本以上の独立行をインターリーブして FP 加算レイテンシを隠す」か、行をベクタレーンに対応させる転置ロード。前者は純粋なスカラコードで unsafe 不要。後者は 4x4/8x8 転置のコストと依存チェーン長が同じため、レイテンシ律速では優位性が小さい。
- 水平・垂直のバンド融合は PBI-50 で実測悪化済み（1.47 -> 1.51-1.62ms）。フルプレーン中間 `horiz` がキャッシュに乗るため、融合のメモリ削減効果が上回らない。
- https://docs.rs/image/latest/image/ など画像クレートの単純実装より、`fast_image_resize` 系は SIMD と行分割で大きく速いが、現状のホットパスは「加算順序固定」が制約。

### 1.3 モルフォロジー（max filter / dilate）

- van Herk / Gil-Werman（HGW）は任意半径を O(N) で処理し、max は厳密演算なのでバンド分割・評価順序が結果を変えない。
  - https://doi.org/10.1016/0167-8655(92)90069-C
  - https://doi.org/10.1109/34.211471
- 小半径（r=1..=3）は直接タップ + 垂直 reduce が VHG より速い（PBI-51）。
- **二値入力の特権性**: `{0,1}` 平面では threshold と max が可換なので、dilate は「窓内に 1 があるか」の OR 演算になる。64 bit ワードごとのビット演算なら 64 画素を同時に処理でき、f32 VHG や u8 sliding count より桁違いに速い。`halftone.guard_dilate`（r=9）、`specks.dilate_r10`（r=10）、`mask.dilate_core` / `mask.dilate_feather`（r=2/3）、`ht_halo` の r1 など、既に二値と分かっている呼び出しに限定できる。
- 研究上の SIMD HGW（Kutil & Mraz）は 16 バイト幅で 2.8-3 倍を報告するが、NEON の 16 バイトは f32 4 レーンに過ぎず、本リポジトリの実測では水平 4 行 ILP で 16% 程度に留まった。
  - https://www.cosy.sbg.ac.at/~rkutil/publication/Kutil11c.pdf
- 二分木・連結成分向けの「二値化して先にビット演算」方針は、出力が二値のままの消費者にしか使えない。出力を f32 に戻して blur へ渡す用途では、変換コストを上回る場合のみ採用する。

### 1.4 連結成分ラベリング（CCL）

- 画素単位の BFS/union-find より、行ラン方式（run-based CCL）が一般に優れる。本リポジトリは既に PBI-44 で行ラン union-find へ移行済みだったが、`gid_of_pixel: Vec<u32>`（8.7MB）を全画素分走査して作り、その後に全画素を再走査して small component を拾う二重走査が残っていた。
- ランは `(y, x0, x1)` と所属 root を持っているので、`major_mask` と small component の列挙を ran 単位で直接行える。Pixel 順序はランをスキャン順に処理し、各ラン内で x 昇順に展開すれば従来の走査順と完全に一致し、bit 一致を保てる。
- 並列 CCL のストリップ法（O(1) のラベル統合）は文献上有名だが、本リポジトリは帯域ごとのローカル union-find + 境界統合で既に実装済みで、ラン直接列挙の方が低リスクだった。
  - https://largo.lip6.fr/~lacas/Publications/JRTIP18_LSL.pdf
  - https://arxiv.org/abs/1606.05973

### 1.5 融合とメモリ帯域

- 1 面 1240x1754 f32 は約 8.3MiB。点演算を 1 回減らすだけでも 16.6MiB の読み書きが消える。
- **有効だった融合**: `blurred_rgb_planes` の 3 チャンネル box blur の垂直パスと chroma / color-protection の点演算を、同じ固定 256 行バンド内で融合し、`mr/mg/mb` の 3 フル解像度プレーンを生成しない。水平パスは 3 本の `horiz` のみ。垂直 sliding window の再シード位置を既存 `BOX_BLUR_BAND_ROWS = 256` に揃えることで f32 の加減算順序まで一致する。
- **無効だった融合**: `whiten + feather_blend + snap` を 1 点演算ループに融合すると命令数は約 4% 減るが、wall は 1x 並列 +2.6%、逐次 +7% 悪化した。1 ループあたりのレジスタ圧・分岐・u8 丸めの中間依存が増え、各パスの単純さが失われるため。古典の `fine_blur` 垂直パス + `sharpen_out` 融合も +3% 前後で悪化した。
- 教訓: 「中間プレーンを消す融合」は、融合後もループ本体が単純で自動ベクトル化を保てる場合だけ採る。重い複合点演算を 1 本にまとめる融合は逆効果になりやすい。
- https://github.com/storytold/photocraft/blob/main/docs/iris-blur-performance.md（2026、AVX2/pulp が全体フィルタ時間を改善しなかった実例）
- https://genna.win/blog/convolution-simd/（SIMD 化が却って 2 倍以上遅くなった事例、分岐とスピル）

### 1.6 Rayon と Apple Silicon

- Rayon のグローバルプールは再利用し、呼び出しごとにプールを作らない。`map_row_bands` 系は出力要素数で並列ゲート（`MIN_PAR_ELEMENTS = 1<<16`）を判定しているが、ビットセット平面 `hbits/vbits` は画素数 2.17M に対し 35k ワードしかなく、このゲートに引っかかって逐次実行されていた。`map_row_bands_min` でソース画素数を渡して並列化すると `halftone.guard_dilate` が 2.21ms -> 1.06ms、`specks.dilate_r10` が 2.00ms -> 0.99ms に半減した。
- Apple M1 は 4 P-core + 4 E-core。帯域律速のパスでは 8 スレッドでもスケールしにくく、wall だけで判断せず `/usr/bin/time -l` の instructions retired と peak RSS を併記する。
- QoS を固定する `pthread_set_qos_class_self_np` や P-core のみ運用は将来の検討候補だが、グローバルプールを統合利用する GUI/CLI では効果と副作用の検証が別途必要。今回は未採用。
- https://developer.apple.com/news/?id=vk3m204o
- https://docs.rs/rayon/latest/rayon/struct.ThreadPoolBuilder.html

### 1.7 計測・プロファイリング

- macOS では `/usr/bin/time -l` で real/user/sys、maximum resident set size、instructions retired、cycles elapsed、page faults が取れる。追加ツールなしで命令数差を確認できる。
- 標本プロファイラは samply（`cargo install --locked samply`、release に debug=1）、または Instruments / xctrace。cargo-flamegraph は macOS では xctrace（Xcode 必須）依存。
  - https://github.com/mstange/samply
  - https://github.com/flamegraph-rs/flamegraph
- 本ラウンドは既存 PBI-46 の `profile` feature + `bench_a4 --stages --hash` を主要な可視化に使い、wall の A/B は同一環境で交互実行した中央値と命令数で裏取りした。

### 1.8 割り算・剰余の除去

- `i % w` / `i / w` を画素ループ内で毎回計算していた箇所（`mask.seed`、`analysis.fullres.pass`、`whiten/snap` の 2x 経路、`clamp_invented_chroma`、`feather_blend` の非整列経路）を、行ループ + x ループへ書き換えた。演算の順序は変えず bit 一致を維持。`mask.seed` は開始時プロファイル 2.30ms -> 最終プロファイル 1.45ms（`--runs 5` と `--runs 9` の別時刻計測、参考値。詳細は [実測記録](../eval/2027-01-02-classical-perf-round3.md)）、`analysis.fullres.pass` も小幅改善。
- 整数除算は Apple Silicon でも高コストで、コンパイラが不変除算を magic multiply に変えても命令数・レイテンシ両面で無駄。ループ構造で自明に消せる。

## 2. 本ラウンドの採否一覧

| 案 | 実測（1x、特記なしは交互 A/B と命令数） | 採否 |
|---|---|---|
| 二値 dilate の 64 bit ビットセット化と `map_row_bands_min` 並列化 | `guard_dilate` 2.21 -> 1.06ms、`specks.dilate_r10` 2.00 -> 0.99ms | 採用 |
| `label_components` のラン直接列挙（`gid_of_pixel` 廃止、major_mask を u8 化） | `specks.label` 2.63 -> 1.41ms、`despeckle.label` 3.07 -> 2.04ms、命令数 -3.5% | 採用 |
| box blur 水平パスの 4 行 ILP、VHG 水平パスの 4 行 ILP | `box_blur.horiz` 10.5 -> 9.5ms、`dilate.horiz` 11.6 -> 6.5ms（後続の二値化含む） | 採用 |
| 画素ループ内の除算・剰余除去 | 命令数 -3%、`mask.seed` 2.30 -> 1.45ms（プロファイル参考値） | 採用 |
| RGB 3 チャンネル box blur の垂直パスと chroma 点演算の融合 | 交互 A/B 65.98-67.06 -> 63.30-64.51ms（約 -5%）、peak RSS -26MB | 採用 |
| 二値 u8 プレーンから直接 f32 box blur へ読む `box_blur_binary_u8_f32` | 命令数ほぼ同等（9.867B -> 9.863B）、コード量減、expanded f32 プレーン廃止 | 採用（小粒） |
| whiten + blend + snap の 1 パス融合 | 命令数 -3.9% だが wall +2.6%（並列）、逐次 +7% | 不採用 |
| classical fine_blur 垂直 + sharpen_out 融合 | 命令数 +1.6%、wall +1.8%、逐次 +1.6% | 不採用 |
| dilate 小半径のリングバッファ化 | 命令数同等、wall 改善なし（交互 A/B で有意差なし） | 不採用 |
| 明示 NEON/SSE intrinsic、`wide`/`pulp` 導入 | 依存追加・unsafe 増に対し、行 ILP で十分な改善が得られたため未実施 | 保留 |
| スクラッチプール / `MaybeUninit` | RSS は既に融合で -32MB。プールの安全性設計コストが残るため別 PBI 候補 | 保留 |
| f64 integral image、AVX2/FMA、P-core 限定 QoS | ビット不一致または環境依存が大きく、今回の契約外 | 不採用/保留 |

## 3. 最終実測（2027-01-02）

一次データ・全ラウンド・コマンド・環境: [実測記録](../eval/2027-01-02-classical-perf-round3.md) / [結果 JSON](../eval/2027-01-02-classical-perf-round3-results.json)。

- 環境: Apple Silicon M1（8 論理コア）、macOS Darwin 27.2.0 arm64、rustc 1.101.0、release ビルド、`bench_a4` 合成 A4 150dpi 相当（1x 1240x1754、2x 620x877 -> 1240x1754）。計測時間帯の load average は 5.80-7.81 で変動あり。
- 1x（threads=0、`--runs 9` 交互 4 ラウンド、除外なし全ラウンド中央値）: 73.76ms -> 59.70ms（-19.1%。全 4 ラウンドで各回改善）
- 2x（threads=0、`--runs 9` 交互 4 ラウンド、同条件）: 52.46ms -> 47.16ms（-10.1%）
- 1x 逐次（threads=1、`--runs 3` 交互 3 ラウンド、中央値）: 233.13ms -> 189.84ms（-18.6%）
- 命令数（threads=1、`--runs 2`）: 1x 11.48B -> 9.83B（-14.3%）、2x 9.20B -> 8.73B（-5.1%）
- peak RSS（threads=1、`--runs 2`）: 1x 約 169.8MB -> 約 141.6MB（-16.6%）、2x 約 97.9MB -> 約 94.1MB（-3.8%）
- 出力一致: `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d`（1x）、`665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd`（2x）、`c6281ae53cf2718696f01dead14b02db566408674843d309a0aa13d196fac7f4`（800x600 1x）が threads=0/1 とも導入前と完全一致。

## 4. 未解決・次の候補

- `box_blur.horiz` 9.5ms、VHG `dilate.horiz` 6.5ms は依然大きい。8 行 ILP は r=7/12 で 10% 程度の余地があるが r=1..3 では効果が薄い（微差）。明示 NEON で 4 行レーン化する案は、転置コスト込みの全体計測が必要。
- `analysis.fullres.pass`（3.6ms）の双一次サンプリングは行/列係数の事前展開でまだ詰められる。`sample2` の境界チェック除去が候補。
- `whiten.pass` 4.5ms / `snap.pass` 3.0ms / `blend` 2.2ms は個別パスのまま。融合は逆効果だったので、各パス内の u8 変換と分岐を減らす方向が次候補。
- スクラッチプールによるページフォールト削減は、peak RSS と安全性設計を分けて別 PBI で評価する。
- 実スキャン 150/300dpi での GUI 体感確認（PBI-44 以来の宿題）は未実施。
