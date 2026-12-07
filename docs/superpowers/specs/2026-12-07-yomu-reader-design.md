# Yomu — Native Books, Comics & Manga Reader Design

**Date:** 2026-12-07
**Base Template:** `desk_rust` (Rust Edition 2024 + GPUI `0.2.2`)
**Status:** Ready for Approval

---

## 1. Intent & Why

**Yomu** (読む — "to read") is a fast, native, GPU-accelerated desktop reader for **books, comics, and manga**, built with zero webviews on top of the `desk_rust` starter template.

Users who maintain local collections already organize their files into OS folders by category, series, or genre. Instead of forcing an opaque database import or duplicating files, Yomu mirrors the user's OS directory tree directly as its category/collection hierarchy and lets the user open any supported file to read immediately, while keeping reading progress, bookmarks, and cover thumbnails managed cleanly outside the source folders.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Filesystem-as-Library:** Point Yomu at a configurable root folder (or multiple library roots) and mirror its OS folder hierarchy directly as categories and subcategories.
- **Native Multi-Format Reading (MVP):**
  - **Comics & Manga:** `.cbz` (`.zip` image archives) and image folders (`jpg`, `jpeg`, `png`, `webp`), supporting single-page, double-page spread, vertical continuous scroll (webtoon), LTR (comics) and RTL (manga) reading directions, and zoom/fit modes (`FitWidth`, `FitHeight`, `FitPage`, `Original`).
  - **Books:** `.epub` (clean reflowable text/chapter extraction: headings, paragraphs, emphasis, embedded images, table of contents) plus `.txt` and `.md` files, with configurable font size, line spacing, and reading themes (Dark, Light, Sepia).
- **Non-Destructive Metadata & Progress:** Persist automatic reading progress (current page/chapter/scroll position), last opened timestamp, and cached cover thumbnails in the OS app config/cache directories without modifying the user's library files. Explicit multi-bookmarks per item are deferred to Phase 2.
- **Project Reconfiguration:** Rebrand and configure the cloned `desk_rust` workspace for Yomu (`yomu` binary, `yomu-core`, `yomu-shared`, `yomu-app`, updated `AGENTS.md`, `scripts/`, and i18n strings in `en` and `pt`).

### Non-Goals (MVP)
- **PDF (`.pdf`) and CBR (`.cbr`)** are deferred to **Phase 2** (PDF requires `pdfium-render` + native `pdfium` shared library packaging or `hayro`; CBR requires proprietary RAR handling).
- **Online catalogs / OPDS / sync servers / cloud storage** are out of scope for MVP.
- **Full browser-grade CSS layout engine** for EPUB (MVP targets clean, readable structured reflow, not arbitrary CSS/JS EPUB3 widgets).
- **Editing or annotating** source files (no writing back into `.cbz` or `.epub`).

### Anti-Goals
- Never copy, move, or mutate the user's library files during scanning or reading.
- Never block the GPUI main render thread with archive decompression, image decoding, or directory scanning.
- Never break `desk_rust`'s strict crate boundaries (`yomu-core` and `yomu-shared` must remain 100% free of `gpui` dependencies) or the 500-line per `.rs` file limit.

---

## 3. Constraints

- **Language & UI Toolkit:** Rust Edition 2024, GPUI `0.2.2` (100% native, zero webviews).
- **Workspace Crates & Boundaries:**
  - `yomu-core`: Pure domain models, library scanner, format parsers/readers, error types (`thiserror`). Zero `gpui` or OS windowing dependencies.
  - `yomu-shared`: Persistent TOML settings (`SettingsStore`), reading progress store, path resolution (`dirs`), i18n (`en`, `pt`). Zero `gpui` dependencies.
  - `yomu-app`: GPUI application lifecycle, `AssetSource`, theme tokens, actions/keybindings, views (`LibraryView`, `ReaderView`), background task orchestration.
- **Quality Gates (`scripts/check.ps1`):**
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - Max 500 lines per `.rs` source file.
  - `#![warn(missing_docs)]` on `yomu-core` and `yomu-shared`.
  - No `unwrap()` / `expect()` in runtime code or UI render loops.
- **Cross-Platform:** Use `std::path::Path` / `PathBuf` everywhere; no hardcoded `/` or `\` separators.

---

## 4. Approaches Considered

1. **Approach A — Unified `yomu-core` Domain + Pluggable `ReaderDocument` Engines (Selected)**
   - `yomu-core` defines `LibraryTree` (OS folder scanner), `MediaKind` (`ComicManga` vs `Book`), and a unified reader abstraction with two pure-Rust backends: `ImageArchiveReader` (CBZ + image folders) and `TextBookReader` (EPUB + TXT/MD).
   - `yomu-shared` persists `AppSettings` and `ProgressStore` (keyed by canonical/relative item path).
   - `yomu-app` renders `LibraryView` and `ReaderView`, delegating all file I/O, image decoding, and thumbnail generation to `cx.background_executor()`.
   - *Trade-off:* Requires upfront trait/model design in `yomu-core`, but enforces strict layer separation, keeps files modular (<500 lines), and lets Phase 2 (`PDF`, `CBR`) plug in cleanly without rewriting UI navigation or progress tracking.

2. **Approach B — Separate Independent Viewers in `yomu-app`**
   - `yomu-core` only lists directories; `yomu-app` owns separate `ComicViewer` and `EpubViewer` modules with their own parsing and progress logic.
   - *Trade-off:* Faster to prototype a single screen, but duplicates navigation, shortcuts, progress persistence, and leaks parsing logic into the UI crate.

3. **Approach C — SQLite Indexer + Real-Time File Watcher**
   - Adds `rusqlite` and `notify` for full-library indexing and live FS watching.
   - *Trade-off:* Adds C build dependencies (`sqlite`) and state-sync complexity unnecessary for MVP; direct FS scanning + lightweight disk cover cache is simpler and faster to ship.

---

## 5. Architecture & Detailed Design

### 5.1 Workspace Reconfiguration
Rename and configure the base template for Yomu:
- Rename crates: `desk-core` → `yomu-core`, `desk-shared` → `yomu-shared`, `desk-app` → `yomu-app` (binary name `yomu`).
- Update `AppInfo` (`"Yomu"`), config/cache directory qualifier (`yomu`), `scripts/` (`package.ps1`, `build-installer.ps1`, `installer.iss`, `check.ps1`), `AGENTS.md`, and `i18n.rs`.

### 5.2 Domain Model (`yomu-core`)
- **`library` module:**
  - `MediaFormat`: `Cbz`, `ImageFolder`, `Epub`, `Txt`, `Md`.
  - `MediaKind`: `Comic` (page-based image media) | `Book` (reflowable text media).
  - `CategoryNode`: Represents an OS folder (`name`, `path`, `subcategories: Vec<CategoryNode>`, `items: Vec<LibraryItem>`).
  - `LibraryItem`: `id` (stable relative path or hash), `title` (filename/metadata title), `path: PathBuf`, `format: MediaFormat`, `kind: MediaKind`.
  - `LibraryScanner`: Walks configured root directories, ignores hidden/unsupported files, and sorts naturally (numeric-aware sorting so `Ch 2` < `Ch 10`).
    - *Folder classification rule (design call):* A directory is classified as an `ImageFolder` volume only if it contains supported image files and **no** subdirectories or supported archive/book files (`.cbz`, `.epub`, `.txt`, `.md`). A directory containing subdirectories or archive/book files is always a `CategoryNode` (so `cover.jpg` / `folder.png` inside a series folder will not hide chapters beneath it).
- **`reader` module:**
  - `ImageArchiveReader`: Opens `.cbz` (via `zip`) or `ImageFolder`, indexes sorted image entry names, extracts cover (first image) and individual page bytes on demand.
  - `TextBookReader`: Opens `.epub` (via `zip` + `roxmltree` for `container.xml`, OPF spine/manifest/metadata, NCX/nav TOC, and XHTML chapter parsing into structured `TextBlock` elements: `Heading`, `Paragraph`, `ImageRef`, `CodeOrQuote`) or `.txt`/`.md` (single/sectioned chapters).
  - `ReadingDirection`: `Ltr`, `Rtl`, `Vertical`.
  - `PageLayout`: `SinglePage`, `DoublePage`, `ContinuousScroll`.
  - `ZoomMode`: `FitWidth`, `FitHeight`, `FitPage`, `Original`, `Custom(f32)`.

### 5.3 Persistence & Localization (`yomu-shared`)
- **`AppSettings` (`settings.toml`):**
  - Existing window bounds, theme (`Dark`/`Light`), language (`En`/`Pt`).
  - `library_roots: Vec<PathBuf>` (defaults to empty, prompting folder selection on first launch).
  - `default_reading_direction: ReadingDirection`, `default_page_layout: PageLayout`, `reader_font_size: f32`, `reader_line_height: f32`, `reader_theme: ReaderTheme` (`Dark`, `Light`, `Sepia`).
- **`ProgressStore` (`progress.toml` or `progress.json`):**
  - Maps item key (relative path from library root, or canonical path fallback) to `ReadingProgress`:
    - `position`: `Page(usize)` for image media, or `Chapter { chapter_index: usize, scroll_offset: f32 }` for text media.
    - `total`: total pages or chapters.
    - `completed: bool`, `last_opened_unix: u64`.
    - *Per-item layout overrides (design call):* `reading_direction: Option<ReadingDirection>` and `page_layout: Option<PageLayout>` fall back to `AppSettings` defaults when `None`, allowing RTL manga, LTR comics, and vertical webtoons to coexist in one library.
- **`i18n.rs`:** Localized UI strings for `En` and `Pt` covering library, empty states, reader controls, and settings.

### 5.4 Cache & Background Work
- **Cover Cache:** Stored under `dirs::cache_dir()/yomu/covers/<hash>.png` (or `.webp`/`.jpg`). Generated lazily on `cx.background_executor()` when items become visible or during background scan; UI displays a clean placeholder until the thumbnail is ready.
- **Page Prefetching:** When reading a CBZ/image folder, decode the current page plus `±2` adjacent pages in background tasks and keep a small bounded LRU cache in memory.

### 5.5 UI Views (`yomu-app`)
- **`LibraryView`:**
  - **Left Sidebar:** Collapsible OS folder tree reflecting categories/subcategories, plus "All" / "Recent" quick filters and a "Select Library Folder" / Settings trigger.
  - **Main Grid:** Cards for each `LibraryItem` showing cover thumbnail, title, format badge (`CBZ`, `EPUB`, etc.), and a subtle progress bar. Search/filter input at the top.
  - **Empty State:** Welcoming prompt to add a library folder if `library_roots` is empty.
- **`ReaderView`:**
  - **Image Mode (CBZ / ImageFolder):** Renders decoded page(s) with smooth keyboard/mouse navigation, RTL/LTR/Vertical support, single/double page toggle, zoom/fit controls, and an auto-hiding HUD bar (back to library, page indicator `12 / 140`, layout/direction toggles).
  - **Text Mode (EPUB / TXT / MD):** Clean centered reading column with max-width, chapter navigation sidebar/drawer (TOC), font size & theme controls (Dark / Light / Sepia), and progress indicator.

---

## 6. What Is Left to the Builder

- Exact crate versions for `zip`, `image`, `roxmltree`, and natural-sort helper (or small custom natural comparator in `yomu-core`).
- Visual styling details (spacing, card dimensions, colors within `theme.rs`, SVG icons in `assets.rs`).
- Exact keyboard shortcuts in `keybindings.rs` (following standard reader conventions: Arrow keys / `Space` / `J`/`K` for page turns, `F` for fullscreen, `Esc` to return to library).
- Native folder picker integration (e.g., `rfd` or GPUI `cx.prompt_for_paths` if supported by GPUI `0.2.2`).
