# LapPhoto

LapPhoto is Steve Ward's GPL-3.0-or-later fork of [julyx10/Lap](https://github.com/julyx10/lap). It preserves upstream credits and adds aligned ArcFace ResNet50 recognition, persistent people, face correction and suggestion review, undoable merges, people filters and reversible ignore/rejection controls, and photo-context review with a selected-face highlight.

This fork uses its own application identity (`io.github.kwackers.lapphoto`). Automatic updates are disabled; upstream source changes are reviewed and merged through Git. Windows is the platform tested locally. The upstream documentation and platform support claims below describe the original project unless otherwise stated.

Downloaded AI weights, executable recovery packages and personal library backups are **not included in this public source repository**. InsightFace pretrained weights have separate non-commercial research restrictions; the GPL licence on this source does not grant additional rights to those models. See [third-party notices](THIRD_PARTY_NOTICES.txt) and [recovery and build notes](scripts/README.md).

### Keep People focused on useful identities

Use the People dropdown to switch between **All people**, **Named people**, **Unknown people** and **Ignored people**. Naming is tracked separately from confirming a match.

Choose **Ignore person** from a group's menu to hide it from normal People views and match suggestions. Its identity and future matching appearances remain under **Ignored people**, where **Restore person** makes it visible again.

For statues, paintings or other false detections, open **Review faces** (or **Review suggestions**) and choose **Not a face** on that individual region. Use the People panel menu's **Review rejected face regions** to inspect or restore it. These decisions survive normal indexing; the deliberate **Reset faces** command clears them along with other face data. Neither action removes photos.

Face review starts with no actions selected. Choose one action per face, or click that choice again to clear it. **Correct** stages the chosen person or manual unassignment. Selections carry across pages; **Apply** saves the batch together, while **Cancel** discards it. Reviewing a photo or choosing an action keeps the grid in place.

Review faces opens on **unconfirmed faces**. Tick **Show all faces** to inspect or correct confirmed matches. The face count and pages follow this filter, and pending choices are retained when it changes.

The folder-tree performance and scrolling changes adapt [upstream PR #618](https://github.com/julyx10/lap/pull/618), retaining this fork's nested selections and library guards.

### Add a large collection in stages

Choose the collection's top folder, such as `Photos`, as one album root. Before saving, open **Folders & filters**, choose **Clear selection**, expand the folder tree, and tick the holidays or other subfolders to include. Use **Save & Update** when adding more folders later.

A checked folder includes its files and subfolders; a dash means only part of its tree is included. New folders inherit their parent's selection. Unselected branches are skipped during indexing and hidden from searches, while existing catalogue metadata is retained for later inclusion. Older first-level exclusions keep their existing meaning.

Album roots cannot overlap within one library. If a holiday is already a separate album, adding its `Photos` parent requires a fresh library or consolidating those existing albums first.

### Queued for the next combined build

- [ ] Add **Confirm all on this page** and **Not a face—all on this page** actions to face review. Each stages the chosen action for eligible faces on the currently visible, filtered page. Individual choices can then be unticked or changed before **Apply**. Keep selections on other pages, and preserve the existing **Apply** / **Cancel** workflow without saving or refreshing when a bulk action is selected. Include this with the next set of changes rather than making a separate build for it.
- [ ] Combine the person's **Review / correct faces** and **Review suggestions** menu entries into **Review Faces**. Use two tabs in the person review window: **Assigned faces** and **Suggested matches**. Assigned faces opens on unconfirmed matches and has a **Show confirmed faces** checkbox (a clearer replacement for **Show all faces** in this combined window). Suggested matches instead has **Include more tentative matches**. Keep these filters within their relevant tabs, with counts and pagination for the active tab. Share the photo grid, page-wide actions and **Apply** / **Cancel** footer. Retain pending choices across tab changes and show their combined pending count; switching tabs must not save or discard decisions. Page-wide actions affect only the active tab's visible page. Queue this with the other changes for the next combined build.
- [ ] Make the face-review close button read **OK** when there are no unapplied choices, including immediately after a successful **Apply**, and **Cancel** while choices are pending on any page or tab. Cancel discards only unapplied choices; previously applied changes remain saved. Clearing all pending selections returns the label to OK, while a failed Apply keeps the pending choices and Cancel label.
- [ ] Add **Ignore person** beside the close and Apply buttons when reviewing an active person, available from either review tab. Reuse the existing ignore confirmation. Cancelling that confirmation leaves review open; successful ignoring advances to another person as described below; a failed ignore keeps review open and reports the error. Require pending face edits to be applied first, disabling Ignore with a clear explanation while choices are pending, so it never silently applies or discards corrections. Ignore retains its current group-level semantics: unaccepted suggestions are not automatically ignored. Include both footer improvements in the next combined build.
- [ ] Add **Previous person** and **Next person** controls beside the person's name in the review window, distinct from **Previous page** / **Next page** for face thumbnails. Follow the current People filter, search and sort order across the complete matching list, including people beyond the sidebar's loaded page. Keep the selected review tab and its filter options when changing people, reset face pagination to the first page, and keep the sidebar selection in sync. Require pending choices to be applied before moving to another person; navigation must not silently save or discard them. After Ignore succeeds, keep review open and move to the next remaining person in that view; if there is no next person, use the previous one. Close only when nobody else remains in the view. Disable ordinary Previous/Next person controls at the corresponding ends rather than wrapping around. Include this navigation in the next combined build, replacing the earlier close-after-ignore proposal.

---

<div align="center">
  <img src="docs/public/icon.png" alt="Lap Logo" width="120" style="border-radius: 20px">
  <h1>Lap - Private Local Photo Manager</h1>
  <h3>Open-source desktop photo manager for macOS, Windows, and Linux.</h3>
  <p>
    <a href="https://trendshift.io/repositories/24497?utm_source=repository-badge&amp;utm_medium=badge&amp;utm_campaign=badge-repository-24497" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/repositories/24497" alt="julyx10%2Flap | Trendshift" width="250" height="55"/></a>
  </p>
  <p>
    <a href="https://github.com/julyx10/lap/releases"><img src="https://img.shields.io/github/v/release/julyx10/lap" alt="GitHub release"></a>
    <a href="https://github.com/julyx10/lap/releases"><img src="https://img.shields.io/github/downloads/julyx10/lap/total" alt="GitHub all releases"></a>
    <a href="https://github.com/julyx10/lap/stargazers"><img src="https://img.shields.io/github/stars/julyx10/lap" alt="GitHub stars"></a>
  </p>
</div>

English | [Česky](i18n/README.cs.md) | [Deutsch](i18n/README.de.md) | [Español](i18n/README.es.md) | [Français](i18n/README.fr.md) | [Italiano](i18n/README.it.md) | [Magyar](i18n/README.hu.md) | [Nederlands](i18n/README.nl.md) | [Polski](i18n/README.pl.md) | [Português](i18n/README.pt.md) | [Русский](i18n/README.ru.md) | [Українська](i18n/README.uk.md) | [Tiếng Việt](i18n/README.vi.md) | [中文简体](i18n/README.zh-CN.md) | [中文繁體](i18n/README.zh-TW.md) | [日本語](i18n/README.ja.md) | [한국어](i18n/README.ko.md)

Lap is a free, open-source, local-first photo manager for macOS, Windows, and Linux. Browse and organize your existing photo folders, search with on-device AI, and manage large libraries without a cloud account or subscription.

<div align="center">
  <p><strong><a href="https://julyx10.github.io/lap/">OFFICIAL WEBSITE</a> | <a href="https://julyx10.github.io/lap/demos/lap/index.html">DEMO</a></strong></p>
</div>

> [!IMPORTANT]
> Lap’s only official website is currently [julyx10.github.io/lap](https://julyx10.github.io/lap/).
> `lapphotos.com` is not an official website, has no affiliation with the Lap project, and is neither authorized nor endorsed by the project.

## Download Lap

Please download Lap directly from [GitHub Releases](https://github.com/julyx10/lap/releases) whenever possible, rather than from third-party websites.


| Platform | Package | Note |
| :-- | :-- | :-- |
| **macOS (Apple Silicon / Intel)** | `_aarch64.dmg` / `_x64.dmg` | Notarized by Apple |
| **Windows 10/11 (x64 / ARM64)** | `_x64_en-US.msi` / `_arm64_en-US.msi` | Unsigned. If your browser blocks the download, choose **Keep anyway**. If SmartScreen blocks the installer, choose **More info** → **Run anyway**. |
| **Linux (x64 / ARM64)** | `_amd64.deb` / `_arm64.deb` | For Debian-based distros (Ubuntu, Debian, Linux Mint, etc.) |
| **Linux (x64 / ARM64)** | `_amd64.AppImage` / `_aarch64.AppImage` | Make the file executable, then double-click to run |

### macOS with Homebrew

```bash
brew install --cask lap
```

Previously installed via the `julyx10/lap` tap? See the [migration instructions](https://github.com/julyx10/lap/discussions/567).

## Screenshots

<p align="center">
  <img src="docs/public/screenshots/lap_library.png" alt="Lap local photo library manager" width="900">
  <img src="docs/public/screenshots/lap_map_view.png" alt="Lap map view" width="900">
  <img src="docs/public/screenshots/lap_preview.png" alt="Photo preview in Lap" width="900">
</p>

## Why Lap

- **Private, on-device AI.** Search by description, find similar photos, and browse by face with processing performed locally.
- **Your folders, under your control.** Open existing folders directly. Your originals stay in place, with no required upload or library import.
- **Metadata that works across apps.** Read embedded EXIF/IPTC/XMP and existing sidecars, with support for saving edited metadata to XMP sidecars while leaving original files untouched.
- **Culling built for photographers.** Instant Space-bar preview, auto-advance after rating, autofocus area overlay, four-pane comparison, and duplicate keep rules.
- **Built for libraries with 100,000+ photos and videos.** A native Rust core powers browsing, search, and scanning.
- **Free and open source.** No subscription, no account, no forced ecosystem. 17 languages, on macOS, Windows, and Linux.

## Features

- **Flexible library browsing** by date, folder, location, camera, lens, tags, ratings, and faces, with sorting and search.
- **Folder-first workflow** with multiple libraries, drag-&-drop import/export, copy-paste import/export, batch rename, filesystem sync, and safe move/copy/delete operations.
- **Local AI search** for text prompts, visual similarity, subjects, face clustering, and optional multilingual search in 50+ languages.
- **Metadata import and XMP writeback**: read embedded EXIF/IPTC/XMP and sidecars (ratings, tags, favorites, culling flags, GPS, dates, and more), edit text fields, and write your organization back to XMP sidecars.
- **Smart Albums** save rule-based views with custom grouping, sorting, folder-name filters, and searchable value pickers.
- **Date-organized import** with day, month, year, or single-folder layouts, original filenames, and duplicate skipping.
- **Collections and hierarchical tags** to organize files in bulk, with a drag-to-reorder tag tree and subtree counts.
- **Duplicate cleanup** with keep rules (preferred folders, format, size, date), reclaimable-space summaries, and bulk removal.
- **Culling and comparison tools** including a four-pane comparison viewer and auto-advance.
- **Built-in editing** for crop, arbitrary-angle straighten, rotate, flip, resize, and basic image adjustments.
- **Photo Collage** to compose selected photos into grid, justified-mosaic, or picture-pile layouts.
- **Apple Live Photos and Google Motion Photos** with motion playback and a unified Smart Album filter.
- **RAW + JPEG/HEIC pairs** displayed as one item and kept together during file operations, with a choice of deletion scope.
- **Configurable RAW thumbnails and previews** using RAW rendering or the camera's embedded preview, with adjustable brightness and RAW+JPEG pair display.
- **Customizable File Info** with selectable fields, lazy-loaded details, and an autofocus area overlay in the viewer.
- **Interactive Map View** to explore geotagged photos and videos in clusters that follow your current filters.
- **Offline album browsing** that keeps albums on disconnected or network storage visible with cached thumbnails.
- **Cloud-only file browsing** for OneDrive Files On-Demand and macOS dataless files: indexed and shown without downloading. Lap never downloads them automatically.
- **Light and dark themes**, optionally following the system appearance.
- **Broad format support** for 60+ image, RAW, and video formats, plus Affinity document previews.

## Metadata and Data Ownership

Lap is folder-first. Most of the information shown in Lap is read from your files, and you can choose to write your organization back to standard XMP sidecars so it travels with the files and stays readable by other photo apps.

Lap imports compatible metadata from Lightroom, digiKam, darktable, and ACDSee. Supported fields vary by application.

### Read existing metadata

- Your original photos and videos always remain ordinary files in their existing folders.
- Embedded EXIF, IPTC, and XMP metadata is read when Lap indexes the file: capture date, camera, lens, GPS, orientation, ratings, favorites, keywords, culling flags, descriptions, title, headline, creator, copyright. Turn on **Settings → Metadata → Import metadata** to import the organization fields into the local database; your local edits are preserved.
- When Lap imports metadata from an XMP sidecar, supported sidecar values take precedence over embedded values, including GPS and capture dates.

### Save supported edits to XMP

- Title, headline, description, creator, and copyright are editable in Lap. Edits are saved to the local database.
- **Save Metadata to XMP** writes tags (including hierarchical keywords), ratings, favorites, culling states, title, headline, description, creator, and copyright to sidecars. It preserves unrelated XMP properties and leaves the original files untouched.
- When you rename, move, copy, delete, or import files **in Lap**, Lap updates its local database and keeps XMP sidecars and supported grouped assets — Apple Live Photo components, AAE sidecars, and enabled RAW + JPEG/HEIC pairs — together with the files. When deleting a RAW pair, you can delete either file or both. The shared XMP sidecar stays with the remaining file if you keep one.
- Saving a built-in image edit writes the resulting image to the selected destination.

### What stays in Lap’s database

The following are Lap library data. They are stored in Lap's local database or library configuration:

- Collections, Smart Albums and their rules, grouping, sorting, and ordering
- AI search data, face data, thumbnails, and other index/cache data
- Tags, ratings, favorites, culling states (picks and rejects), and editable text fields are stored in the local database and can be written to XMP as described above.

Edits stay in Lap’s database until you choose **Save Metadata to XMP** for the supported fields. Collections, Smart Albums, AI search data, and face data remain local to Lap and are not included in XMP sidecars. Back up your database to preserve this organization; copying your original files alone does not preserve it.

### Working with files outside Lap

Lap can rescan folders and detect many filesystem changes. With metadata import enabled, it also checks for changes to XMP sidecars. But changes made outside Lap—such as renaming, moving, replacing, or copying files—can disrupt organization that is stored only in Lap.

Rename and move files in Lap to preserve their data in the local database, including collection membership. To share supported metadata with other apps, use **Save Metadata to XMP** and keep the sidecar with the file. If you also manage files outside Lap, back up Lap's database and configuration together with your photos. You can manage the database location and create a backup in **Settings → Storage**.

Deleting Lap's database or configuration removes this local organization and index data, but does not delete your original media files.

## Uninstall Lap

Lap works directly with your existing photo folders. Uninstalling Lap, or deleting its database and cache files, does **not** delete your original photos.

The standard uninstall steps remove the application. To remove Lap completely, quit Lap first, uninstall the application, then delete its local database, thumbnail cache, and configuration files using the cleanup command for your platform.

### macOS

If you installed Lap with Homebrew:

```bash
brew uninstall --cask lap
```

For a manual installation, quit Lap and move `Lap.app` from the `Applications` folder to the Trash.

To remove all Lap database, cache, and configuration files:

```bash
rm -rf "$HOME/Library/Application Support/com.julyx10.lap" \
       "$HOME/Library/Caches/com.julyx10.lap" \
       "$HOME/Library/WebKit/com.julyx10.lap"
rm -f "$HOME/Library/Preferences/com.julyx10.lap.plist"
```

### Windows

Open **Settings > Apps > Installed apps**, find **Lap**, and select **Uninstall**.

Then open PowerShell and remove all Lap database, cache, and configuration files:

```powershell
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "$env:LOCALAPPDATA\com.julyx10.lap"
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "$env:APPDATA\com.julyx10.lap"
```

### Linux

For DEB installations, uninstall the package:

```bash
sudo apt remove lap
```

For a locally installed Arch package, use `sudo pacman -R lap`.

For AppImage installations, quit Lap and delete the downloaded `.AppImage` file.

Then remove all Lap database, cache, and configuration files:

```bash
rm -rf "$HOME/.local/share/com.julyx10.lap" \
       "$HOME/.cache/com.julyx10.lap" \
       "$HOME/.config/com.julyx10.lap"
```

If you selected a custom database storage directory in Lap settings, delete that directory separately after confirming that it contains only Lap database files.

## Build from Source

Requirements: Node.js 20+, pnpm, Rust stable.

```bash
# macOS system deps
xcode-select --install
brew install nasm pkg-config autoconf automake libtool cmake

# Linux system deps
# sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev \
#   patchelf nasm clang pkg-config autoconf automake libtool cmake

# Clone and build
git clone --recursive https://github.com/kwackers/LapPhoto.git
cd LapPhoto
git submodule update --init --recursive
cargo install tauri-cli --version "^2.0.0" --locked
./scripts/download_models.sh            # Windows: .\scripts\download_models.ps1
./scripts/download_ffmpeg_sidecar.sh    # Windows: .\scripts\download_ffmpeg_sidecar.ps1
cd src-vite && pnpm install && cd ..
cargo tauri dev
```

Distribution packages can link against the system libheif (1.17 or newer) instead of the bundled libheif and libde265. Set `LAP_SYSTEM_LIBHEIF=1` for the build. The submodules `third_party/libheif` and `third_party/libde265` are then not needed. HEVC decoding depends on the codec plugins of the system libheif.

### Arch Linux (x86_64)

An experimental source-built Arch recipe is in [`contrib/aur`](contrib/aur/README.md). It has not been published to the AUR, so `yay -S lap` is not available yet. To build and install it locally on Arch Linux:

```bash
cd contrib/aur
makepkg -s
sudo pacman -U lap-<version>-x86_64.pkg.tar.zst
```

The recipe pins an upstream source commit and checksums the bundled AI models and FFmpeg tools. The Arch build disables in-app self-updates so pacman remains responsible for upgrades; other platform builds keep their existing updater. See the recipe guide for build details and outstanding release checks.

## Supported Formats

Lap supports 60+ image, RAW, and video formats.

| Type | Formats |
| :--- | :--- |
| Images | JPG/JPEG/JFIF, PNG, GIF, BMP, TIFF, WebP, HEIC/HEIF/HIF, AVIF, JXL, PSD, EXR, HDR/RGBE, TGA, JPEG 2000 (JP2/J2K/J2C/JPC/JPF/JPX), DDS, DPX, QOI |
| RAW photos | CR2, CR3, CRW, NEF, NRW, ARW, SRF, SR2, RAF, RW2, ORF, PEF, DNG, SRW, RWL, MRW, 3FR, MOS, IIQ, DCR, KDC, ERF, MEF, RAW, MDC |
| Affinity documents | AF, AFPHOTO, AFDESIGN, AFPUB (embedded preview) |
| Videos | MP4, MOV, M4V, MKV, AVI, FLV, TS/MTS/M2TS, WMV, WebM, 3GP, MPG/MPEG, VOB, MOD/TOD, HEVC, ASF. H.264 playback is supported on all platforms, with automatic compatibility processing when native playback is unavailable. HEVC/H.265 and VP9 are natively supported on macOS. |

### Linux Video Playback

If videos don't play, install the GStreamer plugins:

```bash
sudo apt install gstreamer1.0-libav gstreamer1.0-plugins-good
```

## Architecture

- Core: Tauri + Rust
- Frontend: Vue + Vite + Tailwind CSS
- Data: SQLite

### Key Libraries

| Library | Purpose |
| :-- | :-- |
| [LibRaw](https://github.com/LibRaw/LibRaw) | RAW image decoding and thumbnail extraction |
| [libheif](https://github.com/strukturag/libheif) | HEIC/HEIF/HIF image decoding and preview generation |
| [libjpeg-turbo](https://libjpeg-turbo.org/) | Fast JPEG decoding and thumbnail generation |
| [FFmpeg](https://ffmpeg.org/) | Video processing and thumbnail generation |
| [exiftool-rs](https://github.com/Le-Syl21/exiftool-rs) | Rust port of ExifTool |
| [Video.js](https://videojs.com/) | Cross-platform video playback UI |
| [ONNX Runtime](https://onnxruntime.ai/) | Local AI model inference engine |
| [CLIP](https://github.com/openai/CLIP) | Image-text similarity search |
| [InsightFace](https://github.com/deepinsight/insightface) | Face detection and recognition |
| [Leaflet](https://leafletjs.com/) | Interactive map for geotagged photos |
| [daisyUI](https://daisyui.com/) | UI component library |

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

## Privacy

Read the [Privacy Policy](PRIVACY.md) for details on data handling and optional online services.
