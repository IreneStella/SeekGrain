# SeekGrain model guide

[English](MODELS.md) · [简体中文](MODELS.zh-CN.md) · [日本語](MODELS.ja.md)

[Project overview](README.md) · [Downloads](https://github.com/IreneStella/SeekGrain/releases) · [Quick start](QUICKSTART.md) · [Storage](SIZES.md)

## Choosing a model

**Standard (Q8_0)** is the recommended default. **High precision (BF16)** preserves more of the original weight precision and needs about 644 MiB more disk space. On one Windows PC with automatic backend selection, each preset placed a target first in the initial results for **161 of 239** searches. Rankings differed on individual queries.

Both presets are officially supported. The installed edition offers both on first use. Each portable edition includes its own pair and the same three OCR files. Each row lists the main model first and the multimodal projector second.

| Main + projector | Availability | Files incl. OCR (MiB) |
| --- | --- | ---: |
| Q8_0 + Q8_0 | Standard · default | 831.2 |
| BF16 + BF16 | High precision | 1475.3 |
| Q4_K_M + Q8_0 | Supported local import | 709.0 |
| Q5_K_M + Q8_0 | Experimental import | 738.7 |
| Q6_K + Q8_0 | Experimental import | 770.1 |
| BF16 + Q8_0 | Experimental import | 1067.9 |
| Q8_0 + BF16 | Experimental import | 1238.7 |

Q4_K_M is supported only with the specific local file listed below and the Q8_0 projector. A smaller model can still be slower if the GPU check triggers a switch to CPU processing. The four experimental pairs require trusted local files, explicit confirmation and a compatibility check. Neither file size nor weight precision predicts memory use or search quality.

## Setup and recovery

1. Select a preset or **Use local models** on first use. Later, open **Settings → Index → Model settings**. For a local import, select the main GGUF, projector and three OCR files, or the folder containing them. SeekGrain reuses identical files and leaves the originals in place.
2. Check the source and approve any missing downloads separately, even after a previous download. With an empty library, estimated transfers are 556.1 MiB for Q8_0 and 1,474.7 MiB for BF16. Retries or uncompressed downloads can increase these totals.
3. Finish indexing before switching. Keep the indexed files accessible and allow space for both pairs and temporary copies of the index. Verify the selection, confirm the change and restart. Changing the pair, including switching back, pauses search while SeekGrain rebuilds the vectors.

Older versions may not recognize the current index, even after you switch back to the default Q8_0 pair. Before downgrading, quit SeekGrain, back up the entire application and all its data, and check that the target version can read the index.

### Model downloads and Windows proxies

Beta 2 fixes a timeout that could leave model downloads at 0% on networks that require a Windows proxy. SeekGrain checks the route again after each permitted redirect.

After you approve a download, a process proxy takes priority (ALL_PROXY, HTTPS_PROXY, HTTP_PROXY, with NO_PROXY exceptions). Without an override, SeekGrain asks Windows for a route to each destination. It uses only the first proxy Windows returns. Direct access requires an explicit exception or an empty proxy list with direct access allowed. A failed proxy connection never triggers a direct retry. Local inference stays on the loopback interface without a proxy.

HTTP CONNECT was tested. HTTPS proxy endpoints are recognized but unverified. PAC/WPAD, enterprise authentication and TLS inspection remain unverified. SeekGrain has no proxy sign-in dialog, SOCKS support or browser extension integration. It follows up to six HTTPS redirects to listed Hugging Face hosts. Changes to delivery domains can interrupt downloads.

If you see a 407, check access with your network administrator. For timeouts, check whether both Hugging Face and its file hosts are reachable. Keep certificate checks enabled. You can also import trusted files or use a full portable ZIP. Keep proxy addresses, credentials and signed URLs out of issue reports.

### Interrupted download

After canceling, leave the app open and approve the transfer again to resume it. After a restart, incomplete files download from the beginning.

### Missing or damaged files

Restart and restore identical copies through local import to reuse the index, or approve the missing preset files. If a switch is canceled or fails, the previous selection and vectors are retained. Check available space and file access before retrying.

## Search results

> These figures come from an earlier model comparison, before the changes to search in 0.1.1. They describe that sample and the earlier ranking rules.

### Test setup and metrics

- Windows 11 x64, AMD Ryzen AI 7 H 450, 31.2 GiB usable RAM, NVIDIA GeForce RTX 5060 Ti, EmbeddingGemma 2, 256 dimensions, llama.cpp b12024.
- Each pair and backend policy used a fresh full-speed index of the same 243 files spanning text, images, documents, audio and video. Four were skipped and ten failed, including empty or damaged inputs. The remaining 229 files produced 1,277 vectors. All target files had vectors.
- The 239 searches with known targets covered Chinese, English, Japanese, exact strings and file attachments. There were 21 separate searches without a target. Both runs of the 260 queries used the same index for each configuration. No first correct rank changed on the repeat run. Related queries and the small sample limit generalization.

**Top 1, 5 and 10** count searches with at least one correct file within each cutoff, including candidates available through **Show more**. **Initial #1** counts only targets shown first without expansion. These metrics measure file retrieval. They do not measure page or timestamp accuracy. **MRR@10** averages the reciprocal rank of the first correct file, with zero for a miss in the top ten.

### Automatic backend selection

| Main + projector | Initial #1 | Top 1 | Top 5 | Top 10 | MRR@10 | False matches |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Q4_K_M + Q8_0 | 160 | 165 | 191 | 205 | 0.744 | 9 |
| Q5_K_M + Q8_0 | 161 | 166 | 189 | 209 | 0.745 | 10 |
| Q6_K + Q8_0 | 162 | 169 | 193 | 208 | 0.753 | 9 |
| Q8_0 + Q8_0 | 161 | 166 | 192 | 207 | 0.747 | 8 |
| BF16 + Q8_0 | 160 | 166 | 191 | 207 | 0.748 | 8 |
| Q8_0 + BF16 | 162 | 168 | 191 | 208 | 0.752 | 9 |
| BF16 + BF16 | 161 | 166 | 191 | 207 | 0.748 | 8 |

The **False matches** column counts how often a match appeared by default in the 21 searches without a target. For both presets this happened 8 times, with another 12 showing candidates only after expansion. Of the 239 searches with targets, 170 showed a target in the first ten results without expansion for each preset. Expanding the results brought the first-place count from 161 to 166 and the top-ten count to 207. Audio was more difficult. Both presets found a target in the top ten for 63 of 90 audio queries.

### Common CPU comparison

Both embeddings and OCR ran on the same CPU for all seven pairs. This comparison reduces the effect of different backend choices.

| Main + projector | Top 1 | Top 5 | Top 10 | MRR@10 | Mean cosine |
| --- | ---: | ---: | ---: | ---: | ---: |
| Q4_K_M + Q8_0 | 165 | 192 | 205 | 0.744 | 0.989908 |
| Q5_K_M + Q8_0 | 167 | 188 | 208 | 0.746 | 0.996565 |
| Q6_K + Q8_0 | 169 | 190 | 209 | 0.754 | 0.998393 |
| Q8_0 + Q8_0 | 165 | 192 | 209 | 0.745 | 0.999631 |
| BF16 + Q8_0 | 165 | 191 | 208 | 0.745 | 0.999822 |
| Q8_0 + BF16 | 165 | 191 | 209 | 0.744 | 0.999808 |
| BF16 + BF16 | 167 | 191 | 206 | 0.750 | 1.000000 |

BF16 placed a target first in two more searches than Q8_0. Q8_0 placed a target in the top ten in three more. Q6_K with the Q8_0 projector had the most first-place hits in this sample and remains experimental.

To measure **vector fidelity**, we paired 1,277 index vectors by file and position and calculated their mean cosine similarity to the all-BF16 CPU reference. A value near 1 indicates similar vectors. It does not guarantee a better rank or a correct result.

## GPU check and CPU fallback

With automatic selection, each GPU probe must reach a cosine similarity of at least 0.999 against its CPU counterpart for the **same pair**. This check is separate from the BF16 comparison above. On this PC the first three pairs fell back to CPU embeddings. OCR continued on the GPU.

| Main + projector | Minimum cosine | Embedding backend | OCR |
| --- | ---: | ---: | ---: |
| Q4_K_M + Q8_0 | 0.995505 | CPU | GPU |
| Q5_K_M + Q8_0 | 0.997949 | CPU | GPU |
| Q6_K + Q8_0 | 0.996823 | CPU | GPU |
| Q8_0 + Q8_0 | 0.999247 | GPU | GPU |
| BF16 + Q8_0 | 0.999676 | GPU | GPU |
| Q8_0 + BF16 | 0.999334 | GPU | GPU |
| BF16 + BF16 | 0.999872 | GPU | GPU |

## Indexing, latency and memory

### Automatic selection

| Main + projector | Index (min) | Cold (ms) | Warm p50 / p95 (ms) | RAM (MiB) | VRAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Q4_K_M + Q8_0 | 14.0 | 4879 | 14.0 / 24 | 1351.9 | 1210.8 |
| Q5_K_M + Q8_0 | 15.6 | 5619 | 22.0 / 39 | 1297.9 | 1229.2 |
| Q6_K + Q8_0 | 15.4 | 6015 | 21.0 / 37 | 1289.8 | 1237.7 |
| Q8_0 + Q8_0 | 2.0 | 3501 | 9.0 / 23 | 952.2 | 1289.3 |
| BF16 + Q8_0 | 2.3 | 11098 | 8.0 / 22 | 1169.7 | 1404.3 |
| Q8_0 + BF16 | 2.1 | 3296 | 8.0 / 36 | 1467.8 | 1699.5 |
| BF16 + BF16 | 2.2 | 3196 | 10.0 / 39 | 1475.1 | 1811.8 |

### Common CPU

| Main + projector | Index (min) | Cold (ms) | Warm p50 / p95 (ms) | RAM (MiB) | VRAM (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Q4_K_M + Q8_0 | 12.4 | 1742 | 13.0 / 23 | 1330.2 | 1.4 |
| Q5_K_M + Q8_0 | 13.4 | 1801 | 18.0 / 33 | 1279.4 | 1.4 |
| Q6_K + Q8_0 | 13.6 | 1761 | 19.0 / 37 | 1294.2 | 1.4 |
| Q8_0 + Q8_0 | 15.1 | 1761 | 16.0 / 30 | 1337.6 | 1.4 |
| BF16 + Q8_0 | 14.7 | 1775 | 16.0 / 28 | 1455.9 | 1.4 |
| Q8_0 + BF16 | 14.0 | 2216 | 16.0 / 27 | 1731.3 | 1.4 |
| BF16 + BF16 | 15.3 | 3235 | 17.0 / 30 | 1874.4 | 1.4 |

- **Index** measures time from adding the folder to completion at full speed. This mode is off by default. **Cold** measures the time from reopening an existing index after stopping the model service to receiving the first ten results. System file caches were left intact.
- **Warm** measures the search engine’s first page after indexing, including attachments or filters and excluding interface animation. The first of three consecutive requests per query contributed to the median (p50) and 95th percentile (p95).
- **RAM** is the model server’s peak working set. **VRAM** is its sampled peak dedicated GPU memory, including startup checks even for fallback pairs. Samples roughly 1.3 seconds apart can miss brief peaks. These figures exclude the rest of the application and cannot be added to estimate total memory.
- Each configuration had one independent index build and one cold search. System load varied. Timings, memory and rankings may differ on other devices or collections.

## Files, sources and licenses

- [Google EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2) · [ggml-org Q8_0 and BF16](https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/tree/6ea3e3a309d12a4779cfda98b8c19800d2d5da71) · [Mesa compressed Q8_0](https://huggingface.co/biantsh/mesa-models/tree/4523db2f59999b543f29ed799c3970e8227b28c5/llama.cpp) · [Mesa OCR files](https://huggingface.co/biantsh/mesa-models/tree/4523db2f59999b543f29ed799c3970e8227b28c5/onnx/ocr)
- [Community conversions for local import](https://huggingface.co/prithivMLmods/EmbeddingGemma-2-GGUF/tree/ca17235333e975cb5044987c18316b83258b57e4) include Q4_K_M, Q5_K_M and Q6_K. SeekGrain downloads only the two supported presets and OCR files, with approval.
- See the [model notices](licenses/models/SOURCES.md), [Apache 2.0 license](licenses/models/Apache-2.0.txt), [Gemma Prohibited Use Policy](https://ai.google.dev/gemma/prohibited_use_policy) and [third-party notices](THIRD-PARTY.md) for the model cards, OCR sources and applicable terms.

| Unpacked file | Bytes |
| --- | ---: |
| `embeddinggemma-2-Q8_0.gguf` | 309,855,456 |
| `embeddinggemma-2-BF16.gguf` | 557,950,176 |
| `embeddinggemma-2.Q4_K_M.gguf` | 181,694,752 |
| `embeddinggemma-2.Q5_K_M.gguf` | 212,758,816 |
| `embeddinggemma-2.Q6_K.gguf` | 245,764,384 |
| `mmproj-embeddinggemma-2-Q8_0.gguf` | 554,821,056 |
| `mmproj-embeddinggemma-2-BF16.gguf` | 982,074,816 |
| `PP-OCRv6_det_tiny.onnx` | 1,760,696 |
| `PP-OCRv6_rec_tiny.onnx` | 4,470,077 |
| `mesa_line_filter.onnx` | 720,412 |

### SHA-256

Use `Get-FileHash -Algorithm SHA256` on each unpacked file. A matching digest confirms file identity only. Import files from trusted sources.

```text
embeddinggemma-2-Q8_0.gguf
2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135

embeddinggemma-2-BF16.gguf
68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216

embeddinggemma-2.Q4_K_M.gguf
b4cbc2f1035be555f2a98fdf93fe707d5cca75c8b94a30841199ca6de2f465bb

embeddinggemma-2.Q5_K_M.gguf
9984b908bd9a1d8a3c18c61f6ce5d85e5c5521eb0e2489fc3e612d60c490a85b

embeddinggemma-2.Q6_K.gguf
b279ed4cae655b06a2e46fb277ef333dc4e6ba4315a47e021b870c1d4b9b2f1a

mmproj-embeddinggemma-2-Q8_0.gguf
0531309472a6bc6f4b146c3736eee7795ec9db1903c25490d3c937490cef6dd8

mmproj-embeddinggemma-2-BF16.gguf
cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd

PP-OCRv6_det_tiny.onnx
e987bf563858fea8c3480f4a0377d70d170cd231cab8348f1928b1d29525635f

PP-OCRv6_rec_tiny.onnx
356408c28c7d7134b79bb34da8794ba34b43995d36bc9c161e27650fe8085833

mesa_line_filter.onnx
60f707748d1282b48ee19eeec4b81cc7e01218d1bfc38622824ee4e83f8fc2f4
```
