---
license: apache-2.0
base_model:
- google/embeddinggemma-2
tags:
- mesa
- embeddings
- ocr
- litert
- gguf
- onnx
---

# Models for Mesa

Model files that [Mesa](https://page.mesa.app) downloads.

## Layout

- `llama.cpp/`: the embedding model on the desktop (GGUF, run by llama.cpp).
- `onnx/ocr/`: text recognition on the desktop (run by ONNX Runtime).
- `litert/embedding/`: the embedding model on Android (run by LiteRT), one general file plus files compiled for specific NPUs.
- `litert/ocr/`: text recognition on Android, converted from `onnx/ocr/`.

## Packed files

Every file is stored packed with zstd:

- The original file is cut into pieces of 16 MiB
- Each piece is compressed as its own zstd fram
- The frames follow one another in one `.zst` file.

## Modified files

These files were changed by Mesa from the originals:

| File | Original |
|---|---|
| `onnx/ocr/PP-OCRv6_det_tiny.onnx.zst` | PaddleOCR PP-OCRv6 tiny detector |
| `onnx/ocr/PP-OCRv6_rec_tiny.onnx.zst` | PaddleOCR PP-OCRv6 tiny recognizer |
| `litert/ocr/PP-OCRv6_det_tiny.tflite.zst` | PaddleOCR PP-OCRv6 tiny detector |
| `litert/ocr/PP-OCRv6_rec_tiny.tflite.zst` | PaddleOCR PP-OCRv6 tiny recognizer |
| `litert/embedding/embeddinggemma-2-740m_Qualcomm_SM8750.litertlm.zst` | Google's EmbeddingGemma 2 LiteRT files |

## Licenses

EmbeddingGemma 2, PaddleOCR and the files Mesa made are all Apache 2.0. See `LICENSE`.