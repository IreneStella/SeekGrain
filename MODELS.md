# Choose a model · 选择模型 · モデルの選び方

[Downloads](DOWNLOADS.md) · [First steps](QUICKSTART.md) · [Model sources and licenses](THIRD-PARTY.md)

## English

**Start with Standard (Q8_0).** It needs 831 MiB for all five files. High precision (BF16) uses 1,475 MiB. On our Windows test PC each preset showed the target first in 161 of 239 searches. Counting results available through **Show more**, each ranked a target first in 166 searches and in the top ten in 207. The order sometimes changed. Choose BF16 if you want to retain more of the original weights’ precision and have the space. The difference in file size does not predict RAM, GPU memory or ranking quality.

- Both Standard (Q8_0 main model and projector, the default) and High precision (BF16 for both files) are supported download presets. Choose either one in the installer edition. A portable copy already has the corresponding pair and all three OCR files. Missing files require your approval, even if you have downloaded other models before.
- To use your own files, choose **Use local models** or open **Settings → Index → Model settings**. Select the main GGUF, the multimodal projector and the three listed OCR files. Verify the pair and restart. Identical files are reused. Keep the original files available when switching. Search pauses while the app rebuilds vectors.
- For a smaller main model, SeekGrain supports local import of the exact Q4_K_M file below with the Q8_0 projector. If the GPU check switches processing to the CPU, searches may take longer even with the smaller model. The other four pairs in the tables are experimental. These use Q5_K_M or Q6_K with the Q8_0 projector, or mix Q8_0 and BF16. They require local files, confirmation and a compatibility check. Only import files you trust.
- To resume a canceled transfer, keep the app open and approve again. If you restart the app, incomplete files will download again. For missing or damaged files, restart and restore the same contents or approve the missing files. Check free space and preserve the originals. [Storage details](SIZES.md)

## 简体中文

**建议先用标准精度 Q8_0。** 五个文件共约 831 MiB，高精度 BF16 约 1,475 MiB。在同一台 Windows 电脑上，239 条有目标查询中，两种预设各有 161 条直接把目标排在首位。计入「查看更多」中的候选后，各有 166 条首位命中，207 条进入前十。个别查询的排序有所不同。如果想尽量保留原始权重的精度、磁盘空间也足够，可以选 BF16。文件大小不能直接说明内存、显存用量或检索效果。

- 正式支持两种下载预设。默认的标准精度使用 Q8_0 主模型和投影，高精度的两个文件均为 BF16。安装版首次使用即可任选一种。便携版已包含对应组合和三个 OCR 文件。即使以前下载过其他模型，补齐缺项仍需重新同意。
- 首次设置时选择「使用本地模型」，或进入「设置 → 索引 → 模型配置」。选取主模型、投影和三个 OCR 文件。应用会复用内容相同的文件。验证后重启即可切换。重建向量期间会暂停搜索，请保持原始文件可用。
- 如需更小的主模型，寻微支持从本地导入下表指定的 Q4_K_M，搭配 Q8_0 投影。显卡校验未通过时会改用 CPU，可能更慢。表中 Q5_K_M、Q6_K 搭配 Q8_0 投影，以及 Q8_0 和 BF16 混用的两种组合仅供实验，需导入可信文件、确认来源并通过兼容性验证。
- 取消后保持应用开启，重新同意即可在本次运行中续传。重启后，未完成的文件需要重新下载。如有缺失或损坏，请重启并恢复内容相同的副本，或同意补齐缺项。请保留原件并预留[足够空间](SIZES.md)。

## 繁體中文（港澳地區）

建議先用標準精度 Q8_0。五個檔案共約 831 MiB。高精度 BF16 約佔 1,475 MiB，未必搜得更準。在同一部電腦測試的 239 次搜尋中，兩者各有 161 次直接將目標排在首位。計入展開後的結果，則各有 166 次。安裝版首次使用可直接選擇，便攜版已包含所需模型。如要轉換組合，可在設定的索引頁匯入可信的主模型、投影及三個 OCR 檔案，核對後重新啟動。重新建立向量期間會暫停搜尋。兩款下載預設均獲正式支援。主模型和投影預設均為 Q8_0，高精度則同為 BF16。另支援從本機匯入下表指定的 Q4_K_M，配合 Q8_0 投影使用。表中其餘四款組合只供實驗，須自行匯入、確認來源並通過相容性檢查。取消下載後，請保持程式開啟並再次同意，便可續傳。

## 繁體中文（台灣地區）

建議先使用標準精度 Q8_0。五個檔案共約 831 MiB。高精度 BF16 約占 1,475 MiB，搜尋結果不一定更準。在同一台電腦測試的 239 次搜尋中，兩者各有 161 次直接將目標排在第一位。計入展開後的結果，則各有 166 次。安裝版首次使用即可選擇，免安裝版已包含所需模型。您可在設定的索引頁面匯入可信的主模型、投影和三個 OCR 檔案，通過驗證後重新啟動。重建向量期間會暫停搜尋。兩種下載預設皆正式支援。主模型和投影預設皆為 Q8_0，高精度則皆為 BF16。也支援從本機匯入下表指定的 Q4_K_M，搭配 Q8_0 投影使用。表中其餘四種組合僅供實驗，須自行匯入、確認來源並通過相容性檢查。取消下載後，請保持程式開啟並再次同意，即可續傳。

## 日本語

**まずは標準の Q8_0 がおすすめです。** ダウンロード用のプリセットは 2 種類を正式にサポートしています。メインモデルとプロジェクターは標準設定では両方とも Q8_0、高精度では両方とも BF16 です。 必要なファイルは五つで、合計約 831 MiB です。高精度の BF16 は約 1,475 MiB です。1 台の Windows パソコンで検索した 239 件のうち、どちらも 161 件で目的のファイルが最初から先頭に表示されました。「さらに表示」で見られる候補も含めると、それぞれ 166 件で先頭に、207 件で上位 10 件に入りました。個々の順位は変わることがあります。重みの精度を重視し、空き容量に余裕がある場合は BF16 を選べます。ファイルサイズだけではメモリ使用量や検索の精度は判断できません。

- インストーラー版では初回にどちらでも選べます。ポータブル版には対応するモデルと OCR ファイルが入っています。以前に別のモデルを取得した場合でも、不足分のダウンロードには同意が必要です。
- 初回に手元のファイルを使うか、「設定 → インデックス → モデル設定」でメインモデル、プロジェクター、三つの OCR ファイルを選んでください。同じ内容のファイルは再利用されます。検証後に再起動すると組み合わせが変わります。ベクトルの再作成中は検索が一時停止するため、元のファイルを移動しないでください。
- 下表で指定した Q4_K_M と Q8_0 プロジェクターの組み合わせは、ローカルからの取り込みに対応しています。GPU の整合性チェックで CPU に切り替わるとかえって時間がかかることがあります。表の残りの 4 通りは実験用です。Q5_K_M または Q6_K に Q8_0 プロジェクターを使う場合と、Q8_0 と BF16 を混在させる場合が該当します。信頼できるファイルを取り込み、入手元を確認して検証してください。
- ダウンロードを中止しても、アプリを閉じずにもう一度同意すれば続きから取得できます。再起動後は途中のファイルを使いません。破損や不足がある場合は再起動し、同じ内容のファイルを戻すか、不足分を取得してください。[必要な空き容量](SIZES.md)

## Results · 对比结果 · 比較結果

Main + projector · 主模型 + 投影 · メイン + プロジェクター

| Pair | Files incl. OCR, MiB | Auto | First | Top 5 | Top 10 | MRR@10 | Index, min | Warm p50, ms |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| Q4_K_M + Q8_0 | 709.0 | CPU* | 165 | 191 | 205 | 0.744 | 14.0 | 14.0 |
| Q5_K_M + Q8_0 | 738.7 | CPU* | 166 | 189 | 209 | 0.745 | 15.6 | 22.0 |
| Q6_K + Q8_0 | 770.1 | CPU* | 169 | 193 | 208 | 0.753 | 15.4 | 21.0 |
| Q8_0 + Q8_0 | 831.2 | GPU | 166 | 192 | 207 | 0.747 | 2.0 | 9.0 |
| BF16 + Q8_0 | 1067.9 | GPU | 166 | 191 | 207 | 0.748 | 2.3 | 8.0 |
| Q8_0 + BF16 | 1238.7 | GPU | 168 | 191 | 208 | 0.752 | 2.1 | 8.0 |
| BF16 + BF16 | 1475.3 | GPU | 166 | 191 | 207 | 0.748 | 2.2 | 10.0 |

`CPU*` means the embedding model switched to CPU after the GPU check. OCR still used the GPU. 显卡一致性未通过，嵌入模型自动改用 CPU，文字识别仍用显卡。GPU の整合性チェックで、埋め込みモデルの処理が CPU に切り替わった組み合わせです。文字認識には引き続き GPU を使いました。

The next table keeps every pair on the same CPU. Its final column measures mean similarity of matched index vectors to BF16. 下面统一使用 CPU。最后一列为相同片段的索引向量与全 BF16 的平均余弦相似度。次の表はすべて同じ CPU での比較です。右端は同じ区間の索引ベクトルを BF16 と比べた平均コサイン類似度です。

| Pair | First | Top 5 | Top 10 | MRR@10 | Cosine |
|---|---:|---:|---:|---:|---:|
| Q4_K_M + Q8_0 | 165 | 192 | 205 | 0.744 | 0.989908 |
| Q5_K_M + Q8_0 | 167 | 188 | 208 | 0.746 | 0.996565 |
| Q6_K + Q8_0 | 169 | 190 | 209 | 0.754 | 0.998393 |
| Q8_0 + Q8_0 | 165 | 192 | 209 | 0.745 | 0.999631 |
| BF16 + Q8_0 | 165 | 191 | 208 | 0.745 | 0.999822 |
| Q8_0 + BF16 | 165 | 191 | 209 | 0.744 | 0.999808 |
| BF16 + BF16 | 167 | 191 | 206 | 0.750 | 1.000000 |

With both presets on CPU, BF16 ranked the target first in two more searches, while Q8_0 placed it in the top ten in three more. Neither preset led on both measures.

在同一台电脑上都用 CPU 检索，BF16 把目标排在首位的次数比 Q8_0 多 2 次，Q8_0 把目标排进前十的次数则多 3 次。这些小差距不足以判断哪一种更适合你的文件库。

CPU にそろえると、先頭に正解が来た検索は BF16 が 2 件多く、上位 10 件に入った検索は Q8_0 が 3 件多くなりました。わずかな差なので、どちらが適しているかはファイルの内容によって変わります。

### Reading the numbers · 如何解读 · 見方

Windows 11 x64 · Ryzen AI 7 H 450 · 31.2 GiB usable RAM · RTX 5060 Ti · EmbeddingGemma 2 · 256 dimensions · llama.cpp b12024 · full-speed indexing

The model server alone used up to about 1,289 MiB of dedicated GPU memory with Q8_0 and 1,812 MiB with BF16 in the automatic runs. These sampled peaks exclude the rest of the app and can vary by PC.

自动选择处理设备时，模型服务的专用显存用量采样峰值约为 1,289 MiB（Q8_0）和 1,812 MiB（BF16）。实际运行还要为应用的其他部分留出空间。

処理デバイスを自動選択したとき、モデルの処理だけで使用した専用 GPU メモリの観測値は、最大で Q8_0 が約 1,289 MiB、BF16 が約 1,812 MiB でした。アプリ全体の必要量はこれより大きくなる場合があります。

Each pair built a new index of the same collection of text, images, documents, audio and video. Of 243 files, four were skipped and ten failed, leaving 229 with embeddings. The 239 searches with targets included Chinese, English, Japanese, exact strings and attachments. Both tables include results available through **Show more**. Audio was harder to find. With automatic backend selection both presets placed the target in the top ten in 63 of 90 audio searches. MRR@10 averages 1 divided by the first correct rank, with zero for a miss. Higher vector similarity does not ensure a better rank. For 21 separate searches without a target, both presets showed a match by default on 8 with automatic backend selection. A suggestion can be wrong. Warm latency measures the search engine’s first page after indexing. System load varied, so timings are approximate. This small collection cannot predict your results.

每种组合均用同一批 243 个文件单独建库。4 个未收录，10 个处理失败，229 个成功生成向量。239 条有目标的查询涵盖中英日文、精确字符串及附件。两张表都计入「查看更多」中的候选。音频较难找。自动选择处理设备时，90 条音频查询中，两种预设各有 63 条在前十找到了目标。MRR@10 是首个正确结果排名的倒数均值，前十未命中记零。相似度衡量向量接近程度，不能代表检索正确率。另有 21 条无目标查询，在自动后端下两种预设各有 8 条默认显示匹配项，请核对原件。耗时按全速索引及预热后检索引擎首屏计算，系统负载有波动。样本有限，结果不代表所有设备和文件库。

同じ 243 ファイルで組み合わせごとにインデックスを作り直しました。4 件は対象外、10 件は処理できず、229 件でベクトルを作成できました。正解を決めた 239 件には中国語、英語、日本語、文字列、添付ファイルの検索が含まれます。両方の表で「さらに表示」の候補も数えました。音声の検索は難しく、処理デバイスを自動選択した場合、両プリセットとも 90 件中 63 件で上位 10 件に入りました。MRR@10 は最初の正解の順位の逆数を平均したもので、上位 10 件に正解がなければ 0 とします。ベクトルが似ていても順位が良くなるとは限りません。該当ファイルのない別の 21 件では、自動選択時に両プリセットとも 8 件で一致候補が最初から表示されました。時間は高速モードでのインデックス作成と、その後の検索エンジンの初回表示分を測った目安です。負荷や環境、ファイルの内容によって結果は変わります。

## Files · 文件核对 · ファイルの照合

[Google](https://huggingface.co/google/embeddinggemma-2) · [ggml-org Q8_0 / BF16](https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/tree/6ea3e3a309d12a4779cfda98b8c19800d2d5da71) · [Community imports](https://huggingface.co/prithivMLmods/EmbeddingGemma-2-GGUF/tree/ca17235333e975cb5044987c18316b83258b57e4) · [OCR](https://huggingface.co/biantsh/mesa-models/tree/4523db2f59999b543f29ed799c3970e8227b28c5/onnx/ocr)

The app downloads only the two supported presets and the three OCR files, with your approval. [Mesa](https://huggingface.co/biantsh/mesa-models/tree/4523db2f59999b543f29ed799c3970e8227b28c5/llama.cpp) provides compressed Q8_0 copies. These hashes identify the uncompressed files. Check the [model notices](licenses/models/SOURCES.md) and [Gemma Prohibited Use Policy](https://ai.google.dev/gemma/prohibited_use_policy). A matching hash confirms file identity only.

| File | Bytes | SHA-256 |
|---|---:|---|
| `PP-OCRv6_det_tiny.onnx` | 1,760,696 | `e987bf563858fea8c3480f4a0377d70d170cd231cab8348f1928b1d29525635f` |
| `PP-OCRv6_rec_tiny.onnx` | 4,470,077 | `356408c28c7d7134b79bb34da8794ba34b43995d36bc9c161e27650fe8085833` |
| `embeddinggemma-2-BF16.gguf` | 557,950,176 | `68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216` |
| `embeddinggemma-2-Q8_0.gguf` | 309,855,456 | `2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135` |
| `embeddinggemma-2.Q4_K_M.gguf` | 181,694,752 | `b4cbc2f1035be555f2a98fdf93fe707d5cca75c8b94a30841199ca6de2f465bb` |
| `embeddinggemma-2.Q5_K_M.gguf` | 212,758,816 | `9984b908bd9a1d8a3c18c61f6ce5d85e5c5521eb0e2489fc3e612d60c490a85b` |
| `embeddinggemma-2.Q6_K.gguf` | 245,764,384 | `b279ed4cae655b06a2e46fb277ef333dc4e6ba4315a47e021b870c1d4b9b2f1a` |
| `mesa_line_filter.onnx` | 720,412 | `60f707748d1282b48ee19eeec4b81cc7e01218d1bfc38622824ee4e83f8fc2f4` |
| `mmproj-embeddinggemma-2-BF16.gguf` | 982,074,816 | `cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd` |
| `mmproj-embeddinggemma-2-Q8_0.gguf` | 554,821,056 | `0531309472a6bc6f4b146c3736eee7795ec9db1903c25490d3c937490cef6dd8` |
