# SeekGrain · 寻微

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Find files on your Windows PC by name, by a phrase you remember, or by describing what you saw or heard. SeekGrain searches the folders you choose. Your files stay on your computer.

[Download for Windows](DOWNLOADS.md) · [Quick start](QUICKSTART.md) · [Compare models](MODELS.md)

![Searching for a beach photo, then finding a video from a notebook](demos/seekgrain-en.gif)

[Watch the full demo](demos/README.md) for examples of searching with an attachment, finding a PDF page and previewing a recording.

## What can I search for?

- **A photo you can picture.** Try “a dog running on the beach”. You can also attach a photo to find similar files or add a few words to narrow the search.
- **A detail in a document or screenshot.** Type an invoice number, an error code or a line from the text. Open the preview to check the passage or page. OCR makes text in images searchable.
- **A moment in a recording or video.** Describe a scene or enter a phrase. The suggested starting point can be off, so listen or watch to check it.

Press **Ctrl+Shift+Space** from another app. Use the arrow keys to move through results, **Space** to preview and **Ctrl+Enter** to open the containing folder.

## Choose a download

SeekGrain 0.1.0-beta.1 requires Windows 11 x64 and WebView2. Get it from [GitHub Releases](https://github.com/IreneStella/SeekGrain/releases). Read the [terms](licenses/INSTALLER-LICENSE.txt) and compare the package with `SHA256SUMS.txt`. This Beta is [unsigned](CODE-SIGNING.md). If Windows or your organization blocks it, leave those protections in place.

| Package | What you get |
|---|---|
| Installer | Installs for your Windows account. Choose a model on first use or import files you already have. |
| Portable Q8_0 | The standard models are included. Extract the entire ZIP to a writable folder. |
| Portable BF16 | The higher-precision models are included. This is the largest download. |

**Start with the default Q8_0.** Both Q8_0 and BF16 are supported download presets. In a comparison of 239 searches with known answers on an RTX 5060 Ti, Q8_0 and BF16 each showed a target as the first result 161 times without using **Show more**. The rankings differed on some queries. BF16 uses about 644 MiB more disk space for the models. [See the results and limitations](MODELS.md).

For a smaller main file, you can import the listed Q4_K_M with the Q8_0 projector. The Q5_K_M, Q6_K and mixed Q8_0/BF16 pairs in the guide are experimental. Use only trusted files. Switch in **Settings → Index → Model settings**. Changing the pair restarts the app and rebuilds search vectors.

## Start searching

1. Choose your language and read the agreement. For the installer, approve the missing model files or choose **Use local models**.
2. Add a folder and choose which file types to index. You can exclude subfolders, pause indexing and remove folders later.
3. Type a search when the first results are ready. Let indexing finish before judging what is missing.

> By default, SeekGrain indexes files in the background with reduced resource usage to minimize disruption to your everyday work. If you are indexing a large collection of files and would like to finish sooner, you can enable **Start indexing at full speed** in **Settings → Index**. This mode may use more system resources while indexing.

## What stays on this PC?

Parsing, OCR, indexing and search run locally. Once the models and runtime are installed, you can search offline. No account or telemetry is required. Model downloads contact Hugging Face after you approve them. WebView2 has its own network services.

The index can reveal file names and contents. Portable copies keep it in the adjacent `data` folder. Quit from the tray and back up your data before updating. [Privacy](PRIVACY.md) · [Known limitations](KNOWN-ISSUES.md)

## Source and support

SeekGrain is an independent project based on [Mesa](https://github.com/biantsh/mesa), with contributions adapted from [DigUp](https://github.com/ARahim3/DigUp), [DigUp-RS](https://github.com/Ocean572/DigUp-RS) and [DigUpPlus](https://github.com/Sucotasch/DigUpPlus). It uses EmbeddingGemma 2 through llama.cpp. [Build instructions](BUILD.md) · [MIT license](LICENSE) · [Third-party notices](THIRD-PARTY.md)

[Report a bug or suggest a feature](https://github.com/IreneStella/SeekGrain/issues/new/choose) with a small, non-sensitive example. Keep vulnerabilities out of public issues. [Security policy](SECURITY.md)
