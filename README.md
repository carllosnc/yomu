<div align="center">

<img src="assets/logo.png" alt="Yomu" width="85" height="85" />

# Yomu

<p>
  <strong>Fast, native GPU-accelerated desktop reader for books, comics, and manga</strong>
</p>

[![CI](https://github.com/carllosnc/yomu/actions/workflows/ci.yml/badge.svg)](https://github.com/carllosnc/yomu/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](Cargo.toml)
[![GPUI](https://img.shields.io/badge/GPUI-0.2.2-2fe50b.svg)](Cargo.toml)

</div>

Built in **Rust (Edition 2024)** with **GPUI**, Yomu delivers an instant-startup, zero-webview native reading experience across Windows, Linux, and macOS.

<p align="center">
  <img src="assets/screenshot.png" alt="Yomu comic reader screenshot" width="100%" />
</p>

## Features

- **Comics & Manga**: `.cbz` / `.zip`, `.cbr` / `.rar`, `.cb7` / `.7z`, `.cbt` / `.tar`, image folders, and `.pdf`
- **Books**: `.epub`, `.mobi`, `.txt`, and `.md`, with theme-aware highlighting for links and URLs
- **Library Management**: Multi-folder selection, incremental folder-based category scanning with a collapsible folder tree, cached cover thumbnails, natural sorting, and persistent reading progress
- **Native UI**: GPU-accelerated rendering via `gpui`, embedded fonts (`Inter`, `JetBrains Mono`) and SVG icons, dark/light themes, keyboard shortcuts, and localization (`en`, `pt`)

## Architecture

```text
yomu/
├── Cargo.toml                 # Root workspace manifest & release profiles
├── CHANGELOG.md               # Version history (Keep a Changelog)
├── RELEASING.md               # Standardized release workflow & SemVer guide
├── AGENTS.md                  # Architecture & coding standards for AI agents
├── assets/                    # Logo, icons (ICO, PNG), and embedded fonts
├── crates/
│   ├── yomu-core/             # Pure domain logic, library scanner, format readers, errors
│   ├── yomu-shared/           # Persistent TOML settings, progress store & i18n (en, pt)
│   └── yomu-app/              # Native GPUI desktop application (UI, theme, actions, assets)
├── scripts/
│   ├── check.ps1              # Workspace quality, test, file-size, and boundary checks
│   ├── generate-icon.ps1      # Icon generator (icon.png & icon.ico)
│   ├── package.ps1            # Windows portable .zip bundler + SHA256
│   ├── build-installer.ps1    # Windows Inno Setup .exe builder + SHA256
│   └── installer.iss          # Inno Setup configuration
└── .github/workflows/
    ├── ci.yml                 # Format, Clippy, and multi-OS Build & Test
    └── release.yml            # Tag-triggered Windows & Linux release pipeline
```

## Quick Start

### Prerequisites

- **Rust** (stable, Edition 2024) with `rustfmt` and `clippy`
- **Windows**: Windows 10/11 SDK (`fxc.exe` for GPUI DirectX shader compilation)
- **Linux**: `libgtk-3-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libfontconfig1-dev`, `libvulkan-dev`, `libwayland-dev`

### Run & Verify

```bash
# Run the desktop application
cargo run -p yomu-app

# Run all workspace tests
cargo test --workspace

# Check formatting & strict Clippy lints
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

On Windows, you can also run all quality, test, file-size, and boundary checks in one command:

```powershell
powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1
```

### Packaging (Windows)

```powershell
# Generate portable .zip + .sha256
powershell -ExecutionPolicy Bypass -File ./scripts/package.ps1

# Build Inno Setup installer (.exe + .sha256)
powershell -ExecutionPolicy Bypass -File ./scripts/build-installer.ps1
```

## License

MIT — see [LICENSE](LICENSE).
