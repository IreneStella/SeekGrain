# Model files and use

EmbeddingGemma 2 © Google DeepMind. The standard and high-precision options use [ggml-org GGUF files](https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/tree/6ea3e3a309d12a4779cfda98b8c19800d2d5da71), converted from [Google EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2). SeekGrain distributes these files unchanged in the corresponding portable ZIP. The installer includes no weights. See the accompanying model cards and the [Apache 2.0 license](https://www.apache.org/licenses/LICENSE-2.0). Follow the [Gemma Prohibited Use Policy](https://ai.google.dev/gemma/prohibited_use_policy).

| File | SHA-256 |
|---|---|
| embeddinggemma-2-Q8_0.gguf | 2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135 |
| mmproj-embeddinggemma-2-Q8_0.gguf | 0531309472a6bc6f4b146c3736eee7795ec9db1903c25490d3c937490cef6dd8 |
| embeddinggemma-2-BF16.gguf | 68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216 |
| mmproj-embeddinggemma-2-BF16.gguf | cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd |

Both options use [Mesa's three OCR files](https://huggingface.co/biantsh/mesa-models/tree/4523db2f59999b543f29ed799c3970e8227b28c5/onnx/ocr), including the PP-OCRv6 tiny detector and recognizer and Mesa line filter. Mesa also supplies compressed copies of the standard pair. File hashes refer to the unpacked contents. See the Mesa model card, license and notices for PaddleOCR and RapidOCR.
