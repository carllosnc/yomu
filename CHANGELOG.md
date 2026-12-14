# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-14

### Fixed
- Released GPUI `RenderImage` textures via `window.drop_image` on page/thumbnail eviction, theme toggle, chapter switch, and reader exit to prevent multi-gigabyte memory leaks.

### Added
- Added reader screenshot to `README.md`.

## [0.1.0] - 2026-12-10

Initial public release.

### Added
- Native GPU-accelerated desktop reader (`yomu-app`) powered by GPUI (`0.2.2`), with strict separation of domain logic (`yomu-core`) and persistence/localization (`yomu-shared`).
- Book reader supporting `.epub` (nested NAV/NCX table of contents, chapter anchors, embedded images, XHTML sanitization), `.txt`, and `.md` with viewport-aware pagination, section progress bar, Dark/Light/Sepia themes, font zoom, wheel/edge-click page turns, TOC drawer auto-scroll, text selection, and Quote Card PNG export / clipboard copy.
- Exact reading block persistence and restoration for text books across sessions.
- Comic, manga, and PDF reader supporting `.cbz`, `.cbr`, `.cb7`, `.cbt`, `.pdf` (via `hayro`), and image folders with Single/Double/Continuous Scroll layouts, LTR/RTL reading direction, zoom/pan, thumbnail sidebar, PDF theming, text selection, and link handling.
- Library management with multi-folder scanning, automatic subfolder categories, search, `All`/`Recent` filters, folder reload/remove context menus, async cover thumbnail caching, and in-app `en`/`pt` language switcher.
- `.mobi` book support (PalmDOC decompression, section splitting, cover extraction) with a dedicated `MOBI` library badge.
- Rich text rendering for EPUB/MOBI: inline bold/italic spans, list items, separators, and clickable-style link highlighting for HTML anchors and plain URLs, using a theme-aware link color for Dark/Light/Sepia.
- Multi-folder selection in the "Add folder" dialog, with case-insensitive deduplication on Windows.
- Click left/right zones of the image reader to go to the previous/next page (respecting LTR/RTL direction).
- `ROADMAP.md` outlining upcoming work (e.g. packing loose images into archives).
- Automated GitHub Actions CI (`ci.yml`), cross-platform release workflow (`release.yml`), and Windows packaging scripts (`package.ps1`, `build-installer.ps1`).

### Changed
- Wider library sidebar and redesigned folder tree with indentation guide lines, aligned folder icons, and non-shrinking item counts.
- Library roots are scanned incrementally: folders appear as soon as each root finishes, adding folders no longer rescans existing roots, and a "Scanning folders..." placeholder replaces the blank grid.

### Fixed
- Library scanning is now single-pass and skips symlinks, `node_modules`, and cache directories (`CACHEDIR.TAG`, e.g. Cargo `target/`), fixing very slow or seemingly stuck folder additions.
- Clippy dead-code error on non-Windows targets for the clipboard DIB encoder.

### Security
- Updated archive and serialization dependencies to resolve RustSec advisories reported by `cargo audit`.
