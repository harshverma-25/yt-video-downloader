# YT Video Downloader

YT Video Downloader is a fast, lightweight Windows desktop application built with **Tauri v2 (Rust + TypeScript/Vite)** for downloading single videos, audio tracks, and full playlists powered by [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), and [Deno](https://deno.land/).

[![GitHub release](https://img.shields.io/github/v/release/harshverma-25/yt-video-downloader?include_prereleases&style=flat-square)](https://github.com/harshverma-25/yt-video-downloader/releases)
[![License: Unlicense](https://img.shields.io/badge/license-Unlicense-blue.svg?style=flat-square)](https://unlicense.org/)
[![Platform: Windows 10 / 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-blue.svg?style=flat-square)](https://github.com/harshverma-25/yt-video-downloader/releases)

---

## 🎬 Application Preview

<div align="center">
  <img src="assets/preview.jpg" alt="YT Video Downloader v2.0.0" width="100%" style="max-width: 850px; border-radius: 8px; box-shadow: 0 4px 12px rgba(0,0,0,0.3);" />
  <p><sub><i>YT Video Downloader v2.0.0 — Clean dark interface with segmented format controls, playlist inspector, and real-time queue management.</i></sub></p>
</div>

---

## Download & Installation (Windows)

No Python, Node.js, or development tools required. Standalone 64-bit Windows builds (~2 MB) are published on [GitHub Releases](https://github.com/harshverma-25/yt-video-downloader/releases).

### 1. Windows Installer (`YT-Video-Downloader-Setup.exe`)
- **Direct Download**: [**Download Latest Setup.exe**](https://github.com/harshverma-25/yt-video-downloader/releases/latest/download/YT-Video-Downloader-Setup.exe)
- Per-user NSIS wizard installer (no Administrator UAC prompt required).
- Stores configuration and downloaded tools in `%LOCALAPPDATA%\yt-video-downloader`.
- Registers a clean uninstaller in Windows Settings (Apps & Features).

### 2. Portable Version (`YT-Video-Downloader-Portable.zip`)
- **Direct Download**: [**Download Latest Portable.zip**](https://github.com/harshverma-25/yt-video-downloader/releases/latest/download/YT-Video-Downloader-Portable.zip)
- Zero installation required: extract the ZIP anywhere (e.g., USB drive or local folder).
- Activated via `portable.txt` next to `YT-Video-Downloader.exe`; keeps all settings and tools inside `<folder>\data\`.
- Completely isolated from host AppData and registry.

### Edition Comparison

| Feature | Windows Setup Installer | Portable Edition |
|---|---|---|
| **File Type** | `.exe` NSIS installer (~2 MB) | `.zip` archive (~2.4 MB) |
| **Admin Rights** | Not required | Not required |
| **Settings Location** | `%LOCALAPPDATA%\yt-video-downloader` | `<folder>\data\` |
| **Dependency Binaries** | `%LOCALAPPDATA%\yt-video-downloader\bin` | `<folder>\data\bin\` |
| **Registry Footprint** | Standard user uninstall entry | Zero registry entries |

---

## Features (v2.1.0)

- **Native Tauri v2 + Rust Core**: ~5 MB standalone binary with instant startup, async Tokio process management, and zero console window flicker.
- **16× Turbo Downloads (`aria2c` + Force IPv4)**: Uses `aria2c` (`-x 16 -s 16 -k 1M`) and `-4` to bypass YouTube per-connection throttling and slow IPv6 routes.
- **High-Effect Dark UI**: Instant link preview with thumbnails, segmented format selector (`BEST`, `MP4`, `MP3`), custom quality popover, drag-and-drop URLs, and queue filters (`All`, `Active`, `Done`).
- **True Pause & Resume**: Pause active downloads at any time and resume seamlessly from `.part` files (`--continue`).
- **Playlist Inspector**: Fetch any YouTube playlist (`--flat-playlist -J`), filter tracks by title, and batch-download selected videos.
- **Built-in Media & Update Controls**: Visual toggles for Embed Thumbnail, Subtitles, Chapters, SponsorBlock, plus automatic in-app GitHub Release update notifications.
- **Automatic Parallel Dependency Setup**:
  - Downloads `yt-dlp`, `ffmpeg`, `ffprobe`, `deno`, and `aria2c` concurrently on first launch.
  - Verifies pinned SHA-256 checksums for `ffmpeg`/`ffprobe` and enforces Zip-Slip path-traversal protection for archives.
  - Auto-updates `yt-dlp` in the background when idle.

---

## System Requirements

- **Operating System**: Windows 10 (64-bit) or Windows 11 (64-bit) with WebView2 (pre-installed on Windows 10/11)
- **Architecture**: x64 (64-bit)
- **Network**: Internet connection for media downloads and initial backend tool setup

---

## Building from Source

### Prerequisites
- [Node.js](https://nodejs.org/) (v20+)
- [Rust](https://www.rust-lang.org/tools/install) (stable)

### Commands
```powershell
# Install frontend dependencies
npm ci

# Run Rust unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# Run in live development mode
npm run tauri dev

# Build production executable & NSIS installer
npm run tauri build
```

---

## Project Structure

```
yt-video-downloader/
├── .github/
│   └── workflows/
│       └── release.yaml       # Automated Windows NSIS + Portable ZIP releases
├── assets/
│   ├── preview.png            # Demo preview poster image
│   ├── yt.gif                 # Looping demo animation for README
│   └── yt.mp4                 # Application demonstration video
├── src/
│   ├── main.ts                # Frontend UI logic & Tauri IPC bindings
│   └── styles.css             # Dark theme & animations
├── src-tauri/
│   ├── src/
│   │   ├── config.rs          # TOML settings & presets
│   │   ├── dep_dl.rs          # Parallel dependency downloader & SHA-256/Zip-Slip checks
│   │   ├── downloader.rs      # Async yt-dlp process manager & pause/resume
│   │   ├── lib.rs             # Tauri commands & window close cleanup
│   │   ├── main.rs            # Windows entrypoint
│   │   ├── paths.rs           # Portable/installed isolation & binary path cache
│   │   └── playlist.rs        # Playlist fetcher & metadata/thumbnail cache
│   ├── capabilities/          # Tauri v2 security capabilities
│   ├── icons/                 # Application icons
│   ├── Cargo.toml             # Rust dependencies
│   └── tauri.conf.json        # Tauri & NSIS bundler config
├── index.html                 # Application shell
├── package.json               # Frontend scripts & Tauri CLI
├── README-PORTABLE.txt        # Bundled portable edition guide
└── LICENSE                    # The Unlicense
```

---

## License & Attribution

Released into the public domain under **The Unlicense**. See [LICENSE](LICENSE) for details.
- Powered by [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), and [Deno](https://deno.land/).
- Originally forked from open-source work by `dsymbol`, now maintained independently at [https://github.com/harshverma-25/yt-video-downloader](https://github.com/harshverma-25/yt-video-downloader).
