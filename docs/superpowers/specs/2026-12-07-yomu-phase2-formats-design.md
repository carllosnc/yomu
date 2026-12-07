# Yomu Phase 2 — PDF & Full Comic/Manga Archive Support Design

**Date:** 2026-12-07
**Branch:** `feat/yomu-reader`
**Status:** Ready for Approval

---

## 1. Intent & Why

Phase 1 delivered the Yomu workspace, OS-folder-as-categories library, `.cbz`/`.zip`/image-folder reading, and `.epub`/`.txt`/`.md` reading. Phase 2 expands Yomu to cover **PDF** and **all common comic/manga archive formats** (`.cbr`, `.cb7`, `.cbt`) while keeping the application **100% self-contained** with zero external runtime DLLs or CLI tools.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **All Common Comic/Manga Archives (`MediaKind::Comic`):**
  - `.cbz` / `.zip` (existing)
  - `.cbr` / `.rar` (via `unrar`)
  - `.cb7` / `.7z` (via `sevenz-rust`)
  - `.cbt` / `.tar` (via `tar`)
  - `ImageFolder` (existing)
  - Supported image extensions inside any archive or folder: `jpg`, `jpeg`, `png`, `webp`, `gif`, `bmp`, naturally sorted, ignoring `__MACOSX/` and hidden dotfiles.
- **PDF Support (`MediaFormat::Pdf`):**
  - Pure-Rust PDF rasterization via `hayro` (`0.9.0`), wrapped in `PdfReader` inside `yomu-core` (no `pdfium.dll` or external binaries).
  - Supports page count, cover thumbnail generation (page 0 rendered to PNG in `CoverCache`), and fixed HiDPI-scale (`2.0x`) page rendering (`render_page_rgba(index, scale) -> (width, height, Vec<u8>)`) integrated into `ImageReaderView` (GPUI scales the cached `RenderImage` on zoom without re-rasterizing on every zoom step, keeping zooming instant and plugging cleanly into `pages_cache`). Supports `SinglePage`, `DoublePage`, `ContinuousScroll`, `LTR`/`RTL`/`Vertical`, zoom, and `ProgressStore`.

### Non-Goals
- PDF text selection, annotations, form filling, or hyperlink clicking (Phase 2 treats PDF as a page-rasterized reading experience).
- Password-protected PDFs or encrypted RAR/7z archives (return a clean `YomuError::Archive` / `YomuError::Parse` without panicking).
- EPUB inline image rendering or library search input (separate future polish).

### Anti-Goals
- Never require external runtime binaries (`unrar.exe`, `7z`, `pdftoppm`, `pdfium.dll`).
- Never introduce `gpui` into `yomu-core` or `yomu-shared`.
- Never exceed 500 lines per `.rs` file or block the GPUI render thread.

---

## 3. Approaches Considered

1. **Approach A — Self-Contained (`hayro` + `unrar` + `sevenz-rust` + `tar`) (Selected)**
   - `hayro` rasterizes PDFs in pure Rust; `unrar` compiles UnRAR C++ via `cc` at build time; `sevenz-rust` and `tar` are pure Rust.
   - *Trade-off:* Zero external runtime DLLs; `cargo run` and `cargo test` work out of the box. `hayro` is newer than PDFium, so `PdfReader` in `yomu-core` encapsulates it behind a clean API if a backend swap is ever desired.
2. **Approach B — `pdfium-render` + `unrar` + `sevenz-rust` + `tar`**
   - *Trade-off:* Highest PDF fidelity, but requires bundling `pdfium.dll`/`.so`/`.dylib` across all platforms and packaging scripts.
3. **Approach C — External CLI subprocesses**
   - *Trade-off:* Breaks zero-runtime-dependency principle.

---

## 4. Architecture & Design

### 4.1 `yomu-core`
- **`library.rs`:**
  - Extend `MediaFormat` with `Cbr`, `Cb7`, `Cbt`, `Pdf`.
  - `MediaFormat::kind()`: `Cbz | Cbr | Cb7 | Cbt | ImageFolder | Pdf => MediaKind::Comic` (PDF uses the page-based `ImageReaderView` pipeline, with a `PDF` badge in `book_card`).
  - `LibraryScanner` recognizes `.cbr`/`.rar`, `.cb7`/`.7z`, `.cbt`/`.tar`, `.pdf`, and treats folders containing any of those as `CategoryNode` (not `ImageFolder`).
- **`reader/image_archive.rs`:**
  - Extend `ImageArchiveReader` (`ImageSourceKind::{Cbz, Cbr, Cb7, Cbt, Folder}`) to index and extract image bytes from `.cbr`/`.rar` (`unrar`), `.cb7`/`.7z` (`sevenz-rust`), and `.cbt`/`.tar` (`tar`), sharing `is_valid_archive_image` and `natural_cmp`.
- **`reader/pdf.rs`:**
  - `PdfReader`: opens a `.pdf` file, parses via `hayro`, exposes `page_count(&self) -> usize`, `render_page_rgba(&self, index: usize, scale: f32) -> Result<RenderedPage>` (`width: u32`, `height: u32`, `rgba: Vec<u8>`), and `cover_rgba(&self) -> Result<Option<RenderedPage>>`.

### 4.2 `yomu-app`
- **`cover_cache.rs`:**
  - Handle `MediaFormat::Cbr | MediaFormat::Cb7 | MediaFormat::Cbt` via `ImageArchiveReader` and `MediaFormat::Pdf` via `PdfReader::cover_rgba`.
- **`components/book_card.rs`:**
  - Add format badges `"CBR"`, `"CB7"`, `"CBT"`, `"PDF"`.
- **`views/reader_image.rs`:**
  - Abstract `PageSource` (`Archive(Arc<ImageArchiveReader>)` | `Pdf(Arc<PdfReader>)`) so `ImageReaderView` seamlessly renders both image archives and PDF pages with `±2` prefetch, `SinglePage`/`DoublePage`/`ContinuousScroll`, `LTR`/`RTL`/`Vertical`, zoom, and automatic `ProgressStore` persistence.

---

## 5. What Is Left to the Builder

- Exact `hayro`, `unrar`, `sevenz-rust`, and `tar` API calls and crate feature flags.
- Default PDF rasterization scale (e.g., `1.5` or `2.0` for crisp HiDPI rendering).
- Unit tests using minimal valid in-memory/temp `.pdf`, `.cb7`, `.cbt` (and `.cbr` error/corrupted handling if RAR creation isn't available in pure Rust tests).
