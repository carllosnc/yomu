# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-09

### Added
- Native GPU-accelerated desktop reader (`yomu-app`) powered by GPUI (`0.2.2`), with strict separation of domain logic (`yomu-core`) and persistence/localization (`yomu-shared`).
- Book reader supporting `.epub` (nested NAV/NCX table of contents, chapter anchors, embedded images, XHTML sanitization), `.txt`, and `.md` with viewport-aware pagination, section progress bar, Dark/Light/Sepia themes, font zoom, wheel/edge-click page turns, TOC drawer auto-scroll, text selection, and Quote Card PNG export / clipboard copy.
- Exact reading block persistence and restoration for text books across sessions.
- Comic, manga, and PDF reader supporting `.cbz`, `.cbr`, `.cb7`, `.cbt`, `.pdf` (via `hayro`), and image folders with Single/Double/Continuous Scroll layouts, LTR/RTL reading direction, zoom/pan, thumbnail sidebar, PDF theming, text selection, and link handling.
- Library management with multi-folder scanning, automatic subfolder categories, search, `All`/`Recent` filters, folder reload/remove context menus, async cover thumbnail caching, and in-app `en`/`pt` language switcher.
- Automated GitHub Actions CI (`ci.yml`), cross-platform release workflow (`release.yml`), and Windows packaging scripts (`package.ps1`, `build-installer.ps1`).
