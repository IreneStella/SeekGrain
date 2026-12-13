# Build SeekGrain for Windows x64

Use the x64 Developer PowerShell of a licensed Visual Studio installation with C++ desktop support and the Windows SDK. Install Rust for the MSVC target, Node.js with npm, Git, CMake, Ninja and the Vulkan SDK. Put Ninja on PATH and set `VULKAN_SDK` to the SDK directory. The Beta uses Visual Studio Community 2026 18.13.0, MSVC 14.52.37025, Rust 1.98.0 and Node.js 24.17.0. Use a compiler that supports `/experimental:deterministic` and `/pathmap`.

```powershell
Set-Location app
npm ci
npm test -- --maxWorkers=2
& ./scripts/build-beta.ps1
cargo test --release --locked --workspace --manifest-path src-tauri/Cargo.toml
```

The first build needs internet access for locked packages, llama.cpp, Windows inference dependencies, source archives and NSIS. The Beta script checks versions, maps compiler paths, excludes application PDBs and uses the locked Cargo graph. Run tests separately from builds so the runtime directory stays consistent. Windows tests need a normal interactive account and use temporary files, restricted child processes and test registry keys. To run the optional import test, set `SEEKGRAIN_MODEL_FIXTURES` to a test directory containing the [Q8_0 pair and Q4_K_M file](MODELS.md) in `models/embeddinggemma-2` and the three OCR files in `models/ocr`.

## Output and components

- The application is `app/src-tauri/target/release/seekgrain.exe`. The installer is `bundle/nsis/SeekGrain_0.1.0-beta.3_x64-setup.exe` under that release directory. NSIS uses 0.1.0.0 as the numeric file version. The displayed version and upgrade checks use 0.1.0-beta.3.
- Tauri patches a bundle identifier into the installed executable and restores the original output. Keep the original for portable use. The two executables therefore have different digests.
- `scripts/build-llama.mjs` builds llama.cpp b12024 with Vulkan and CPU support. The OCR build uses the locked ort-sys dependency. Keep its WebGPU, Dawn and DXC dependencies. `scripts/copy-windows-runtime.mjs` obtains the Visual C++ runtime from the selected installation. Check [distribution rights](DISTRIBUTION-TERMS.md) before distributing binaries.
- The notices scripts generate the license dialog, runtime inventory and license resources, including verified MPL source archives. Retain the [third-party notices](THIRD-PARTY.md) and the corresponding source files.

For a portable directory include the unpatched application, runtime DLLs, llama directory, licenses, LICENSE and START-HERE.txt. Add a plain `portable` file, empty for Q8_0 or exactly the four ASCII bytes `BF16` for BF16. Put only the two matching, verified GGUF files in `data/models/embeddinggemma-2` and the three verified OCR files in `data/models/ocr`. The marker selects the starting pair for a new database. Never copy a user's index, permissions, settings, receipts, partial downloads or logs into a package.

[Model files](MODELS.md) · [Downloads](https://github.com/IreneStella/SeekGrain/releases) · [Security](SECURITY.md)
