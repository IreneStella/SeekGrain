# Third-party licenses and sources

[IreneStella](https://github.com/IreneStella) maintains SeekGrain. The [MIT license](LICENSE) covers project code and documentation, including the user guides and issue forms. Mesa’s copyright and all upstream notices are preserved. Third-party components, fonts, models, demonstration materials and system runtimes retain their own terms. See [demo credits](demos/README.md). No official affiliation with upstream projects is implied.

| Component | Exact source / use | License / distribution action |
|---|---|---|
| Mesa | v0.1.3, b8fc4f70051cf3bc53c7c2b177e65222055252c8; modified application source | MIT; retain author Biant Shkololli and LICENSE |
| DigUp | dc2651ad8299160bbe91e972f857e1a1599a8419 and b036b07 reference; sensitive-file rules, shot detection, GPU check, IME behavior, result navigation | MIT; Abdur Rahim; see the application license page for attribution |
| DigUp-RS | 47fcd20b7732d62758e33486664b277d21d274a8; encoding detection, index hours, interaction references | MIT; Abdur Rahim; retain notice |
| DigUpPlus | ff45b923160fc7aff54a6464e09177a220b5a339; product interaction reference only | No engine or brand copied; upstream attribution retained |
| EmbeddingGemma 2 | Google f9972ac22e696a105c482202646979e33e4b5a1e; ggml-org GGUF 6ea3e3a309d12a4779cfda98b8c19800d2d5da71; Q8_0 and BF16 main models and projectors | Model cards declare Apache-2.0; preserve license and Google/ggml-org attribution. Google model card also calls for the Gemma Prohibited Use Policy. |
| PP-OCRv6 tiny detector/recognizer | Mesa models 4523db2f59999b543f29ed799c3970e8227b28c5; PaddleOCR → RapidOCR ONNX → Mesa changes | Apache-2.0 per upstream notices and Mesa's modified-files declaration; models unmodified by SeekGrain |
| mesa_line_filter.onnx | Same Mesa models commit; author's own file | Apache-2.0 per author's explicit declaration. Training data/method not published; no independent provenance audit claimed. |
| llama.cpp | b12024 / ddf48f85c933c1f438212a02eb21e7b001d2d37d | MIT + bundled dependency notices; no source changes, build flags selected |
| ORT | 1.31.0 / 402979ac1bef89dcd55add41eaa7277c407599eb; ort 2.0.0-rc.15 | MIT and ThirdPartyNotices; prebuilt Windows dependency artifact provenance retained |
| Dawn / DXC | Dawn v20260916.214021; DXC 397ffb2264b4650c97b2418ec9a0f07228719317 | BSD-style / NCSA and transitive notices in app/notices/bundled |
| Inter | @fontsource-variable/inter, exact package-lock version | OFL-1.1; font license retained. CJK fallback fonts are system fonts and not redistributed. |
| Lucide React | exact package-lock version | ISC; icon notices retained. SeekGrain logo is its own source SVG, not Mesa branding. |
| Unihan | 18.0.0 | Unicode-3.0; generated character-set source includes provenance |
| Microsoft C++ runtime | DLL hashes in the runtime inventory | Microsoft redistributable terms, not MIT; Redist files selected from Community 2026 VC145 14.52.37025; [runtime terms](licenses/microsoft-vc14-2026-runtime.txt) apply |
| Media codecs | Windows Media Foundation plus locked Rust audio decoders | Windows system components not redistributed; Symphonia MPL sources provided. No FFmpeg executable in the Windows package. |

The application license dialog and `licenses/notices.json` contain exact resolved runtime dependencies, license texts and authors. `licenses/SBOM.json` supplements this with package versions and source pointers. `licenses/mpl-sources/` contains the unmodified corresponding source packages for the MPL-2.0 components, each with its original license. Obtain the same source by its listed crates.io version; source archives are provided without charge. Modified MPL-covered files, if ever introduced, must remain available under MPL.

Model sources: [Google](https://huggingface.co/google/embeddinggemma-2), [GGUF conversion](https://huggingface.co/ggml-org/embeddinggemma-2-GGUF), [Mesa model repository](https://huggingface.co/biantsh/mesa-models). See the pinned cards and Apache license in `licenses/models/`, and [Gemma Prohibited Use Policy](https://ai.google.dev/gemma/prohibited_use_policy). These cards grant redistribution on their stated terms; SeekGrain does not claim ownership of model training data or guarantee all third-party rights.

License records describe actual included components, not an assurance that the entire software has passed a legal/security audit.

office2pdf 0.11.0 includes Noto Sans Regular and Noto Serif Regular and Bold (2.015), plus Selawik Regular and Bold (1.01). See the [font notices and full SIL Open Font License 1.1](licenses/DOCUMENT-FONTS.txt) or open **Licenses → Document fonts** in the app. The generated notices include the PDFium copyright and license for the Foxit fonts in the composite NOTICE for typst-assets 0.15.1. They also retain the separate Bitstream Vera license and public domain notice for the DejaVu Sans fonts in pdf_oxide 0.3.78.

The Windows packages use unmodified VC145 Redist files from Visual Studio Community 2026. See the [redistribution list](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution), [Community terms](licenses/microsoft-vs2026-community.txt), [runtime inventory](licenses/SBOM.json) and [distribution terms](DISTRIBUTION-TERMS.md).

The [listed Q4_K_M main model](MODELS.md) with the Q8_0 projector is supported for local import only. The listed Q5_K_M and Q6_K imports are experimental. The prithivMLmods conversion at ca17235333e975cb5044987c18316b83258b57e4 identifies Apache-2.0 and Google EmbeddingGemma 2. No community weights are bundled or downloaded by the app. See [Microsoft localized sources](licenses/TERMS-sources.json) for the V14 runtime documents.
