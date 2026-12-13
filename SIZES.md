# Windows x64 · 0.1.0-beta.3

## App + models · 程序与模型合计 · アプリとモデルの合計

| Windows x64 | Package download | First model download (est.) | App + 5 model files incl. OCR |
|---|---:|---:|---:|
| Installer · Q8_0 | 48.4 MiB | 556.1 MiB | **1,057.2 MiB** |
| Portable · Q8_0 | 655.9 MiB | Included | **1,057.2 MiB** |
| Installer · BF16 | 48.4 MiB | 1,474.7 MiB | **1,701.3 MiB** |
| Portable · BF16 | 888.9 MiB | Included | **1,701.2 MiB** |

At the same precision, both editions use nearly the same space. The last column includes the app and five model files, including OCR. Allow extra space for WebView2 if needed, filesystem allocation, temporary files, indexes and caches. The space needed for search grows with your library.

同一精度下，两种发行形式的占用接近。前两列数字分别为软件包下载量和空模型库首次配置的预计下载量。最后一列是程序和五个模型文件（含 OCR）的合计。实际使用还要为文件系统分配、临时文件、索引、缓存以及可能缺少的 WebView2 留出空间，所需容量随文件库而变。

同じ精度なら、どちらの配布形式でも使用容量はほぼ同じです。パッケージと初回のモデルのダウンロード量を分けて示しています。右端はアプリと OCR を含むモデル 5 ファイルの合計です。実際には、ファイルシステムの割り当て、一時ファイル、インデックス、キャッシュ、未導入の場合は WebView2 の容量も必要です。必要な空き容量は検索対象によって変わります。

## Package files · 软件包明细 · パッケージの内訳

| Windows x64 | Download bytes | Installed or extracted bytes |
|---|---:|---:|
| `SeekGrain_0.1.0-beta.3_x64-setup.exe` | 50,730,414 (48.4 MiB) | 236,972,501 (226.0 MiB) · App only |
| `SeekGrain_0.1.0-beta.3_x64-portable-Q8_0.zip` | 687,712,849 (655.9 MiB) | 1,108,510,282 (1,057.2 MiB) · Includes models |
| `SeekGrain_0.1.0-beta.3_x64-portable-BF16.zip` | 932,066,189 (888.9 MiB) | 1,783,858,766 (1,701.2 MiB) · Includes models |

The installer’s 226.0 MiB includes the uninstaller and excludes models. Each portable total already includes the models. To keep the ZIP and extracted folder on the same drive, allow about 1,713.0 MiB for Q8_0 or 2,590.1 MiB for BF16, plus the extra space above.

安装后的 226.0 MiB 含卸载程序，模型另计。便携版解压后已含模型，无需再加一次。若 ZIP 和解压目录在同一盘，两者合计约为 1,713.0 MiB（Q8_0）或 2,590.1 MiB（BF16），另需预留上文所列空间。

インストール後の 226.0 MiB にはアンインストーラーが含まれ、モデルは別途必要です。ポータブル版の展開後の容量にはモデルも含まれます。同じドライブに ZIP と展開先を置く場合、両方で約 1,713.0 MiB（Q8_0）または 2,590.1 MiB（BF16）を使います。上記の追加容量も確保してください。

## Installer model setup · 安装版模型配置 · インストール版のモデル設定

| Preset | Estimated transfer, bytes | Five files on disk, bytes | Free space check for model download |
|---|---:|---:|---:|
| Q8_0 | 583,118,386 (556.1 MiB) | 871,627,697 (831.2 MiB) | 931.2 MiB |
| BF16 | 1,546,374,406 (1474.7 MiB) | 1,546,976,177 (1475.3 MiB) | 1575.3 MiB |

For an empty library, estimates assume compressed OCR files and compressed Q8_0 weights. Retries or uncompressed downloads can increase traffic. The download check requires space for missing files plus a 100 MiB margin. When switching, the app checks free space again. Allow for both model pairs and temporary copies of the database and vectors.

估算按空模型库、压缩传输 OCR 和 Q8_0 文件计算。重试或改用未压缩文件会增加流量。下载前会检查剩余空间是否足以存放缺少的文件并额外留出 100 MiB。切换模型时会再次检查空间，请为两套模型和数据库、向量的临时副本留出容量。

モデルがない状態で、OCR と Q8_0 の圧縮ファイルを取得する場合の目安です。再試行や非圧縮版の取得で通信量が増えることがあります。ダウンロード前に、不足ファイルの保存容量に加えて 100 MiB の空きがあるか確認します。切り替え時にも空き容量を確認します。両方のモデルとデータベース、ベクトルの一時コピーを保存できる容量を確保してください。

[Downloads](https://github.com/IreneStella/SeekGrain/releases) · [Model comparison](MODELS.md) · [模型指南](MODELS.zh-CN.md) · [モデルガイド](MODELS.ja.md)
