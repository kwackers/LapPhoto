# Scripts

Utility scripts for the Lap project.

## 1. download_models

Downloads AI model files (CLIP + InsightFace) required for the app to `src-tauri/resources/models/`. Both scripts pin model revisions and verify SHA-256 before reusing cached files or publishing new downloads; a mismatch stops the build.

### Usage

**macOS / Linux:**
```bash
./scripts/download_models.sh
```

**Windows (PowerShell):**
```powershell
.\scripts\download_models.ps1
```

### Models Downloaded

| Model | Source | Purpose |
|-------|--------|---------|
| `tokenizer.json` | OpenAI CLIP ViT-B/32 | Text tokenization |
| `text_model.onnx` | CLIP ViT-B/32 (quantized) | Text embedding |
| `vision_model.onnx` | CLIP ViT-B/32 (quantized) | Image embedding |
| `det_500m.onnx` | InsightFace Buffalo-S | Face detection |
| `w600k_r50.onnx` | InsightFace Buffalo-L / ArcFace ResNet50 | Face recognition |

Face recognition refines and aligns faces using detail from readable local originals, with cached previews as a fallback. After upgrading from the MobileFaceNet model (`w600k_mbf.onnx`), reset each existing face index before indexing again: embeddings from different recognition models must not be mixed. Resetting the face index discards generated people groups and their names.

## 2. download_ffmpeg_sidecar

Downloads FFmpeg and FFprobe sidecar binaries for the current platform into `src-tauri/resources/ffmpeg/`. This ensures the packaged app can include the sidecar binaries with releases built from source.

The Bash script pins numeric GitHub asset IDs and verifies SHA-256 for both existing Linux architectures, including pre-staged files. Other platforms retain their existing release URLs without checksum verification. Fresh downloads fail on HTTP errors and use temporary files before promotion. See [build-input provenance and checksum maintenance](../contrib/aur/README.md); this does not add Arch ARM packaging support.

### Usage

**macOS / Linux:**
```bash
./scripts/download_ffmpeg_sidecar.sh
```

**Windows (PowerShell):**
```powershell
.\scripts\download_ffmpeg_sidecar.ps1
```

### Sidecar Files Downloaded

| Platform | Files |
|----------|-------|
| macOS Intel | `ffmpeg-x86_64-apple-darwin`, `ffprobe-x86_64-apple-darwin` |
| macOS Apple Silicon | `ffmpeg-aarch64-apple-darwin`, `ffprobe-aarch64-apple-darwin` |
| Linux x86_64 | `ffmpeg-x86_64-unknown-linux-gnu`, `ffprobe-x86_64-unknown-linux-gnu` |
| Linux aarch64 | `ffmpeg-aarch64-unknown-linux-gnu`, `ffprobe-aarch64-unknown-linux-gnu` |
| Windows x86_64 | `ffmpeg-x86_64-pc-windows-msvc.exe`, `ffprobe-x86_64-pc-windows-msvc.exe` |

## Downloader integrity regression tests

Run `python -m unittest discover` from the repository root to discover the downloader suite. For verbose downloader-only output, use `python -m unittest discover -s scripts/tests -v`.
These tests execute the actual Bash downloaders in temporary layouts, replacing only the network transport to exercise corrupt caches, corrupt successful responses, and failed transfers. Real upstream clean-download/cache smoke evidence is recorded in the Phase 1 verification artifact under `.context/`.

`.github/workflows/test-downloaders.yml` runs Bash syntax checks and the downloader-only suite on Linux and macOS for pull requests and `main` pushes that change `scripts/**` or that workflow. It also supports manual dispatch. The suite uses no upstream downloads or build secrets.

## Recovery and publication plan

Recorded 2026-12-04. The user prefers a public source fork with a private recovery archive. A private independent repository is also an option; either can retain a Git `upstream` remote for reviewing and merging updates from `julyx10/lap`.

Complete these prerequisites before setting up publication and Dropbox recovery storage:

- [x] Disable the original project's in-app updater in our build. Git upstream updates remain an explicit review/merge operation.
- [x] Package a Windows build with the exact required models, FFmpeg tools and Visual C++ runtime DLLs.
- [x] Restore and test that package from a fresh folder without downloading assets from upstream. Copy the existing libraries into the fork's separate application-data directory.

Then preserve versioned source and Git history, the actual submodule contents, the runnable package, exact downloaded assets, and the dependencies/toolchain information needed to rebuild. Keep private recovery archives in Dropbox and test restoration. Moving the project folder alone does not capture application data or dependencies stored elsewhere.

Current Windows development data uses `%LOCALAPPDATA%\com.julyx10.lap.debug`: `libraries\*.db` holds the catalog and face decisions, `app-config.json` holds library configuration/state, and per-library folders hold generated caches. The WebView profile and window state also use `%LOCALAPPDATA%\com.julyx10.lap`. Include both locations in recovery planning, using consistent database snapshots. The normal release data directory is `%LOCALAPPDATA%\com.julyx10.lap` unless the fork's application identifier is changed.

LapPhoto uses `io.github.kwackers.lapphoto`, with its own AppData directory. The native updater plugin, its permissions and its endpoint have been removed, and the UI states that updates are installed manually. The original project's packaging/publishing workflows are restricted to the original repository so this public source fork cannot automatically upload packages containing restricted model weights.

`recovery_snapshot.py` captures private source-history bundles, submodule bundles, exact model/FFmpeg assets, SQLite-consistent database snapshots and caches. With `--include-dependencies`, it also preserves Cargo, Rust, pnpm and ONNX Runtime build inputs. It deliberately does not copy Cargo credentials. Store its output privately; it contains catalogue information and separately licensed models.

```powershell
python scripts/recovery_snapshot.py capture --output .cargo/recovery/snapshot --app-data "$env:LOCALAPPDATA\com.julyx10.lap.debug" --include-dependencies
python scripts/recovery_snapshot.py verify --snapshot .cargo/recovery/snapshot
python scripts/recovery_snapshot.py stage --snapshot .cargo/recovery/snapshot --output .cargo/recovery/restored-source
```

`stage` uses only local Git bundles and archived assets. A native Windows rebuild still requires Visual Studio 2022 C++ tools and a Windows SDK, CMake, NASM, Git and Python. The runnable package is a separate recovery route that does not require compilation. The private archive also includes Node/pnpm and offline WebView2/Visual C++ runtime installers.

```powershell
.\scripts\rebuild-offline.ps1 -Snapshot D:\Recovery\release-snapshot -Destination D:\Restored\LapPhoto
```

Verification on Windows, 2026-12-04:

- A source checkout restored from the Git/submodule bundles compiled with Cargo and pnpm offline, using the archived dependencies, Rust toolchain and ONNX Runtime libraries.
- The packaged executable opened the copied libraries, existing photo thumbnails and originals. People sorting and face-review photo highlighting worked in the release build.
- Both copied catalogues passed SQLite integrity checks. Exact fingerprints of all people, face assignments, corrections and merge-history rows matched the original databases after the UI checks.
- Native tests: 419 passed, 7 ignored; the optional local-photo benchmark was excluded. Frontend tests: 27 passed. Recovery helper tests cover live SQLite WAL snapshots and preservation of dependency directories named `lock`.

The release database location is `%LOCALAPPDATA%\io.github.kwackers.lapphoto`. The original development data remains available separately. View preferences in the new WebView profile may need setting again. Catalogue recovery does not back up the original photo folders; keep their separate backup.
