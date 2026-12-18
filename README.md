# SeekGrain · 寻微

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

SeekGrain is a local multimodal file search application for Windows. It searches documents, photos, recordings and videos by filename, exact text or a natural language description. It can locate relevant pages and passages within files. It indexes only the folders you select. All processing takes place on your computer.

**[Download for Windows](https://github.com/IreneStella/SeekGrain/releases)** · [Quick start](QUICKSTART.md) · [Model guide](MODELS.md)

> **Earlier demo.** The GIF and video show an older interface. Result groups, labels, order and when **Show more** appears have changed. See the [quick start](QUICKSTART.md) for 0.1.2.

![Searching for a beach photo, then finding a video from a notebook](demos/seekgrain-en.gif)

[Watch the full demo](demos/README.md) for examples of searching with an attachment, finding a PDF page and previewing a recording.

## Search features

- Search for a photo by describing its content, such as “a dog running on the beach”. OCR also makes text in images searchable.
- Find words inside a document, then inspect the matching passage and page. Filenames, exact strings and semantic clues work together.
- Search a recording or video and preview the suggested passage. Playback positions are approximate. SeekGrain does not produce a verbatim transcript.
- Attach an image or another supported file, add words to narrow the query, or find similar files from a result.
- Open the global search box with **Ctrl+Shift+Space**. Move through results with the arrow keys, preview with **Space**, and show the file's folder with **Ctrl+Enter**.

## Downloads

[Verify SHA-256](QUICKSTART.md#sha-256) · **SeekGrain 0.1.2** · Windows 11 x64

The main window and the global search window now show matches in a single list ordered by relevance. By default, you can scroll through up to three rows. The number of files per row depends on the window width. All three rows may not fit on screen at once. If more results are available, click **Show more** once and keep scrolling.

Even if the file you want is missing, you may see many similar or unrelated files. One file type can fill all three rows. Filter by type and check the preview, especially for similar sounds and suggested playback positions. To search video or audio, first include those types in the index.

[Release notes](CHANGELOG.md) · [Model downloads and Windows proxies](MODELS.md)

| File | Contents and use |
|---|---|
| `SeekGrain_0.1.2_x64-setup.exe` | Current-user installer. Choose a model on first use or import local files. |
| `SeekGrain_0.1.2_x64-portable-Q8_0.zip` | Portable edition with the standard Q8_0 models and OCR files. |
| `SeekGrain_0.1.2_x64-portable-BF16.zip` | Portable edition with the high-precision BF16 models and OCR files. |
| `SeekGrain_0.1.2-source.zip` | Source code, license texts and build instructions. Models and application binaries are excluded. |
| `SHA256SUMS.txt` | Compare the downloaded file with its entry using `Get-FileHash -Algorithm SHA256`. |

Before installation or use, read the [full end-user agreement, MIT license and Microsoft runtime terms](licenses/INSTALLER-LICENSE.txt). The localized installer includes the English original after the translation. The application’s terms dialog also lets you view the original. Each Windows user confirms the terms locally. Model downloads and folder access require separate approval. Silent and passive deployments require prior agreement and `/ACCEPTTERMS=1`. [Deployment and distribution terms](DISTRIBUTION-TERMS.md)

**This release is unsigned.** Windows or your organization may block it. SHA-256 verifies file integrity only. Keep system protections enabled. [Signing policy](CODE-SIGNING.md)

Both **Standard (Q8_0)** and **High precision (BF16)** are supported download presets. Q8_0 is the default. BF16 preserves more weight precision and takes about 644 MiB more disk space. [Model comparison and limitations](MODELS.md)

## Get started

1. Install the application or extract the entire portable ZIP to a writable folder. Keep the runtime and license files. Choose the interface language and review the terms. For the installed edition, approve the missing files or choose **Use local models**.
2. Add only folders you have permission to read. Exclude sensitive material, choose file types and let initial indexing finish. You can pause indexing or remove folders and indexed data.
3. Type a name, exact phrase or description and check the preview. Attach a supported file to combine clues.
4. Adjust language, GPU acceleration, indexing hours and startup behavior in Settings. Indexing may continue after you close the window. Use the tray menu to quit.

> By default, SeekGrain indexes files in the background with reduced resource usage to minimize disruption to your everyday work. If you are indexing a large collection of files and would like to finish sooner, you can enable **Start indexing at full speed** in **Settings → Index**. This mode may use more system resources while indexing.

In **Settings → Index → Model settings**, select a preset or import trusted files. Local import also supports the specified Q4_K_M main model with the Q8_0 projector. After verification, restart to switch. Search pauses while vectors are rebuilt. [Supported and experimental pairs](MODELS.md)

Before updating, quit the app and back up its data. Uninstalling keeps data unless you explicitly choose deletion. Original files in indexed folders are preserved. For portable use, back up the entire adjacent `data` folder and keep original files outside it. Review the [quick start guide](QUICKSTART.md) before moving a portable copy or changing startup settings.

## Privacy

Parsing, OCR, inference, indexing and search run locally. SeekGrain has no account system, telemetry or automatic update service. Model downloads contact Hugging Face only after approval. WebView2 has its own network services. Once the required models and runtimes are present, core search works offline.

The index is unencrypted. Indexes, previews, OCR text, queries and logs can contain sensitive information. Keep them private and avoid sharing a real library or full logs in a public issue. [Privacy details](PRIVACY.md)

## Languages and requirements

The app supports **English, 简体中文, 日本語, 繁體中文（港澳地區） and 繁體中文（台灣地區）**. The installer offers English, Simplified Chinese, a shared Traditional Chinese translation and Japanese.

SeekGrain targets **Windows 11 x64** with Microsoft Edge WebView2 Runtime. GPU inference uses Vulkan. OCR uses Direct3D 12/WebGPU. CPU fallback is available. Testing used an RTX 5060 Ti. Performance and compatibility vary by device.

For an empty model library, estimated downloads are **556.1 MiB** for Q8_0 and **1,474.7 MiB** for BF16. The five files occupy **831.2 MiB** and **1,475.3 MiB** respectively. Allow additional space for extraction, indexes, caches and model changes. The installer may download WebView2 if missing. [Storage requirements](SIZES.md)

## Known limitations

Search can miss files or return weak matches. OCR with mixed scripts, complex Japanese filters, environmental sounds and abstract descriptions remain challenging. Suggested media positions can point to the wrong passage. External page and time navigation and media playback depend on viewer and codec support. [Known limitations](KNOWN-ISSUES.md)

Testing was limited to one Windows system. A clean virtual machine, other devices and a physically disconnected setup were not tested. The document reader can still run out of resources despite its 4 GiB memory limit. Dependency advisories, including those for quick-xml 0.38.4, remain open. [Security policy](SECURITY.md)

## Build from source

Build on Windows x64 with a properly licensed Visual Studio C++ toolchain, Windows SDK, Rust MSVC, Node/npm, CMake/Ninja and Vulkan SDK. Exact versions, locked dependencies and runtime provenance are documented in [BUILD.md](BUILD.md).

```powershell
Set-Location app
npm ci
& ./scripts/build-beta.ps1
```

## Credits, license and feedback

SeekGrain is an independent project based on [Mesa](https://github.com/biantsh/mesa), retaining its Tauri + React + Rust and llama.cpp foundation. It draws on selected implementations and interaction designs from [DigUp](https://github.com/ARahim3/DigUp), [DigUp-RS](https://github.com/Ocean572/DigUp-RS) and [DigUpPlus](https://github.com/Sucotasch/DigUpPlus). Search uses EmbeddingGemma 2 and OCR. No upstream endorsement is implied.

SeekGrain's own code uses the [MIT license](LICENSE), with Mesa and other upstream notices retained. Models, Microsoft runtimes and other third-party content have separate terms. [Sources and obligations](THIRD-PARTY.md) include model policies and MPL corresponding source.

[Report a bug or suggest a feature](https://github.com/IreneStella/SeekGrain/issues/new/choose) with a small, non-sensitive example. Keep vulnerabilities out of public issues. [Security policy](SECURITY.md)
