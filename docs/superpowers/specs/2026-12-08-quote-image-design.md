# Quote Image Generation Design

**Date:** 2026-12-08  
**Status:** Draft (Pending Approval)

## 1. Intent & Why

Readers often want to save or share memorable passages from books they read in Yomu. This feature lets a user select any text passage while reading, right-click to choose **Generate Quote Image**, and preview/export a styled, shareable PNG card containing the quote, book title, author (when available), and reading location (page number and/or chapter, depending on format).

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Universal text-format support:** Work in both the PDF reader (`ImageReaderView` + `pdf_overlay.rs`) and the EPUB/TXT/MD reader (`TextReaderView`).
- **Text selection in `TextReaderView`:** Add mouse-drag text selection, visual highlight, and `Ctrl+C` copy to `TextReaderView`, matching the existing PDF selection experience.
- **Right-click context menu:** Right-clicking on an active selection opens a floating context menu with **Copy** and **Generate Quote Image**.
- **Format-aware metadata:**
  - **PDF:** Book title, 1-based page number (e.g. `Page 42`), and chapter/outline title if available.
  - **EPUB / TXT / MD:** Book title, author (when present in metadata), and current chapter title/number (no page numbers, since reflowable text has no fixed pages).
- **Pure-Rust quote card renderer:** Render crisp, high-resolution (1080×1350) quote cards in `yomu-core` using `ab_glyph` and `image`, with embedded `Inter` fonts.
- **In-app preview & export modal:** Preview the generated card, switch between card presets (**Light**, **Dark**, **Sepia**), and export via **Save PNG** (and **Copy Image** if supported by `gpui = "0.2.2"`).
- **Bilingual UI:** Add `En` and `Pt` strings in `yomu-shared::i18n::Strings`.

### Non-Goals
- OCR or text selection on scanned/image-only PDFs or comic archives (`.cbz`, `.cbr`, `.cb7`, `.cbt`, image folders).
- Persistent quote/highlight library or bookmarking system.
- Free-form card layout editor or custom font picker.

### Anti-Goals
- Blocking the GPUI main render thread during card rasterization or PNG encoding.
- Introducing webview/HTML rendering or heavy native C/C++ dependencies.
- Violating crate boundaries (`yomu-core` and `yomu-shared` must not depend on `gpui`) or the 500-line-per-file limit.

## 3. Constraints

- **Workspace:** Rust Edition 2024, `gpui = "0.2.2"`, `image = "0.25"` (already in `Cargo.toml`).
- **Crate boundaries:** `yomu-core` and `yomu-shared` cannot depend on `gpui`.
- **Quality gates:** `#![warn(missing_docs)]` in `yomu-core` and `yomu-shared`, max 500 lines per `.rs` file, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`.

## 4. Approaches Considered

1. **Direct pure-Rust card renderer (`ab_glyph` + `image`) — Selected**
   - Renders the card background, accent bar, quote mark, wrapped quote text, and metadata footer directly to an `image::RgbaImage` and PNG bytes.
   - **Trade-offs:** Minimal new dependency (`ab_glyph` only, pure Rust), fast compile times, deterministic unit tests in `yomu-core`, and DPI-independent 1080×1350 output. Complex vector effects (e.g., soft drop shadows) require a bit more manual pixel math.
2. **SVG template + `resvg` (`usvg` / `tiny-skia`) — Rejected**
   - Easier vector styling and drop shadows, but pulls in a significantly heavier dependency tree with slower compile times and still requires manual text wrapping in Rust.
3. **GPUI offscreen element capture / HTML Canvas — Ruled out**
   - `gpui = "0.2.2"` has no cross-platform offscreen element-to-PNG API, and HTML/webview rendering violates Yomu's 100% native architecture.

## 5. Architecture & Design

### 5.1 `yomu-core::quote_card` (Pure Domain Renderer)
- **Data types:**
  - `QuoteCardStyle`: `Light`, `Dark`, `Sepia`.
  - `QuoteLocation`: `{ page: Option<usize>, chapter: Option<String> }`.
  - `QuoteCardInput`: `{ quote: String, book_title: String, author: Option<String>, location: QuoteLocation, style: QuoteCardStyle }`.
  - `QuoteCardImage`: `{ width: u32, height: u32, rgba: Vec<u8> }` with `encode_png(&self) -> Result<Vec<u8>>`.
- **Rendering:**
  - Fixed 1080×1350 canvas (4:5 social-share aspect ratio).
  - Accepts font bytes (`regular: &[u8]`, `bold: &[u8]`) so `yomu-app` passes its already-embedded `Inter-Regular.ttf` and `Inter-Bold.ttf` without duplicating assets in `yomu-core`.
  - Word-wraps quote text to fit within padded margins, auto-scaling font size down for longer passages (with graceful ellipsis if a selection exceeds the maximum card capacity).
  - Draws a clean card surface, accent bar / decorative quotation mark, wrapped quote body, subtle divider, and footer with book title, author (if any), and formatted location (`Page 42`, `Chapter 3 — Title`, or both).

### 5.2 Text Selection in `TextReaderView`
- Add a focused submodule (e.g. `crates/yomu-app/src/views/reader_text_selection.rs`) to keep `reader_text.rs` under 500 lines.
- Support mouse-drag text selection across rendered text blocks in the current chapter, highlight rects over selected text, and `Ctrl+C` (`CopySelection` action) to copy the selected string.

### 5.3 Right-Click Context Menu
- Add a reusable floating context menu component (`crates/yomu-app/src/components/context_menu.rs`).
- Triggered on `MouseButton::Right` in both `pdf_overlay.rs` (when `pdf_selection.selected_text().is_some()`) and `reader_text.rs` (when text is selected).
- Menu items: **Copy** and **Generate Quote Image**. Dismisses on outside click, `Escape`, or item activation.

### 5.4 Quote Preview & Export Modal
- Add `crates/yomu-app/src/views/quote_modal.rs` (hosted by `ReaderView` or the active reader view).
- Renders the `QuoteCardImage` as a `gpui::RenderImage` scaled to fit the modal.
- Provides preset toggle buttons (**Light**, **Dark**, **Sepia**); switching presets re-renders the card on `cx.background_executor()`.
- **Save PNG** opens a native save-file dialog (defaulting to `<book-title>-quote.png`) and writes the PNG bytes off the UI thread.
- **Copy Image** copies the rendered image to the system clipboard if supported by `gpui = "0.2.2"` (otherwise omitted or replaced by a clear status toast after saving).

### 5.5 Format-Aware Metadata Extraction
- **EPUB / TXT / MD:** `TextReaderView` already holds `title`, `reader.metadata().author`, `chapter_index`, and `chapter.title` / `toc`.
- **PDF:** `ImageReaderView` holds `title` and 0-based `current_page` (displayed as 1-based `Page N`). If `hayro` exposes PDF outline/bookmarks for the current page, include the matching chapter title; otherwise omit chapter and show `Page N`.

### 5.6 Localization (`yomu-shared::i18n`)
Add `En` and `Pt` entries to `Strings` for:
- Context menu: `Copy` / `Copiar`, `Generate Quote Image` / `Gerar Imagem da Citação`
- Modal & presets: `Quote Card` / `Cartão de Citação`, `Light` / `Claro`, `Dark` / `Escuro`, `Sepia` / `Sépia`, `Save PNG` / `Salvar PNG`, `Copy Image` / `Copiar Imagem`, `Close` / `Fechar`
- Location labels: `Page` / `Página`, `Chapter` / `Capítulo`

## 6. Left to the Builder

- Exact color palette values, padding, and font-size scaling thresholds for `Light`, `Dark`, and `Sepia` presets.
- Exact hit-testing implementation for `TextReaderView` selection (e.g. GPUI `TextLayout` / `ShapedLine` or block-level coordinate mapping).
- Verifying `gpui = "0.2.2"` `ClipboardItem` image support and `prompt_for_new_path` behavior on Windows, and checking whether `hayro` exposes PDF outline/bookmarks.
