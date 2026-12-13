# Download SeekGrain · 下载寻微 · ダウンロード

[GitHub Releases](https://github.com/IreneStella/SeekGrain/releases) · [Terms](licenses/INSTALLER-LICENSE.txt) · [Model comparison](MODELS.md) · [模型指南](MODELS.zh-CN.md) · [モデルガイド](MODELS.ja.md) · [Quick start](QUICKSTART.md) · [Space requirements](SIZES.md)

| Windows x64 | Download bytes | Installed or extracted bytes |
|---|---:|---:|
| `SeekGrain_0.1.0-beta.1_x64-setup.exe` | 50,696,313 (48.3 MiB) | 236,737,493 (225.8 MiB) |
| `SeekGrain_0.1.0-beta.1_x64-portable-Q8_0.zip` | 687,648,926 (655.8 MiB) | 1,108,275,274 (1056.9 MiB) |
| `SeekGrain_0.1.0-beta.1_x64-portable-BF16.zip` | 932,002,266 (888.8 MiB) | 1,783,623,758 (1701.0 MiB) |

### English

Use Windows 11 x64 with WebView2. The installer offers two supported download presets, Standard (Q8_0, the default) and High precision (BF16 for both files). You can also import trusted local files. For offline setup with WebView2 already installed, extract the full portable ZIP to a writable directory and run `SeekGrain.exe`. Keep the entire directory together. Choose one package.

Read `INSTALLER-LICENSE.txt` before running the software. Check the filename and compare the full SHA-256 with the matching line in `SHA256SUMS.txt`. If the digests differ, stop. This [unsigned Beta](CODE-SIGNING.md) may be blocked by Windows. Keep protections enabled.

### 简体中文

使用 Windows 11 x64 和 WebView2，任选一个软件包。推荐安装版。正式支持两种下载预设，可选默认的 Q8_0 或全 BF16，也可从本地导入可信模型。已安装 WebView2、希望离线使用时，选一款完整便携版，全部解压到可写目录，再运行 `SeekGrain.exe`。请保留整个目录。

运行前请阅读 `INSTALLER-LICENSE.txt`，按文件名与 `SHA256SUMS.txt` 核对完整哈希。不一致时请勿运行。此 Beta 未签名，如被系统或组织策略阻止，请勿绕过防护。

### 日本語

Windows 11 x64 と WebView2 が必要です。いずれか一つを選んでください。インストール版では、標準の Q8_0 と高精度の BF16 の両方を正式にサポートしています。初回にどちらかをダウンロードするか、信頼できるファイルを取り込めます。WebView2 が導入済みでオフラインで使う場合は、ポータブル版を丸ごと書き込み可能なフォルダーに展開し、`SeekGrain.exe` を起動してください。

実行前に `INSTALLER-LICENSE.txt` を読み、`SHA256SUMS.txt` の該当する行とハッシュ全体を照合してください。一致しない場合は実行しないでください。このベータ版は未署名です。ブロックされた場合は保護機能を無効にしないでください。

### PowerShell · SHA-256

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\SeekGrain_0.1.0-beta.1_x64-setup.exe
```

Substitute the exact name of your file. 请替换为所下载的文件名。ダウンロードしたファイル名に置き換えてください。

`SeekGrain_0.1.0-beta.1-source.zip` contains the [source and build instructions](BUILD.md). The three [MP4 demos](demos/README.md), `LICENSE.txt` and `microsoft-vc14-2026-runtime.txt` are separate attachments. For [privacy](PRIVACY.md) and [security](SECURITY.md) information see the linked policies.
