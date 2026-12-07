# Yomu Reader Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reconfigure the cloned `desk_rust` workspace as **Yomu** and implement the MVP native books, comics, and manga reader (`CBZ` + image folders + `EPUB`/`TXT`/`MD`) with OS-folder-as-categories navigation and automatic reading progress.

**Architecture:** `yomu-core` owns pure domain models (`LibraryScanner`, `ImageArchiveReader`, `TextBookReader`) with zero UI dependencies. `yomu-shared` persists TOML settings, per-item reading progress, and `en`/`pt` i18n strings. `yomu-app` renders `LibraryView` and `ReaderView` in GPUI `0.2.2`, offloading all directory scanning, archive decompression, image decoding, and cover thumbnail generation to `cx.background_executor()`.

**Tech Stack:** Rust (Edition 2024), GPUI `0.2.2`, `zip`, `image`, `roxmltree`, `sha2`, `serde`, `toml`, `thiserror`, `tracing`, `dirs`, `tempfile` (dev).

**Spec:** [2026-12-07-yomu-reader-design.md](file:///d:/Projects/open/yomu/docs/superpowers/specs/2026-12-07-yomu-reader-design.md)

## Global Constraints

- Rust Edition `2024`, GPUI `0.2.2` (100% native, zero webviews).
- Strict crate boundaries: `yomu-core` and `yomu-shared` MUST NOT depend on `gpui` or OS windowing crates.
- `#![warn(missing_docs)]` on `yomu-core` and `yomu-shared`; document all `pub` items.
- Max 500 lines per `.rs` source file (enforced by `scripts/check.ps1`).
- No `unwrap()` or `expect()` in runtime code or UI render loops; use `thiserror` (`YomuError`) and `tracing`.
- Cross-platform paths: always use `std::path::Path` / `PathBuf`.
- All quality gates must pass: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1`.

## Review Focus

- Mixed folder containing `cover.jpg` alongside chapter subdirectories or `.cbz`/`.epub` files must remain a `CategoryNode`, not an `ImageFolder`.
- `.cbz` or `.epub` containing `__MACOSX/`, hidden dotfiles, or non-image metadata (`ComicInfo.xml`) must ignore non-media entries without failing page indexing or cover extraction.
- Corrupted, truncated, or missing archives/files must return `Err(YomuError::...)` without panicking.
- Natural sorting of filenames (`Ch 2.cbz` < `Ch 10.cbz`, `page_9.png` < `page_10.png`) must compare numeric runs numerically.
- Missing or corrupted `settings.toml` / `progress.toml` must fall back to defaults gracefully without panicking.

---

### Task 1: Reconfigure Workspace & Identity for Yomu

**Files:**
- Modify: `Cargo.toml`
- Move/Modify: `crates/desk-core` → `crates/yomu-core`, `crates/desk-shared` → `crates/yomu-shared`, `crates/desk-app` → `crates/yomu-app`
- Modify: `crates/yomu-core/src/error.rs`, `crates/yomu-core/src/lib.rs`, `crates/yomu-core/src/state.rs`
- Modify: `crates/yomu-shared/src/settings.rs`, `crates/yomu-shared/src/i18n.rs`, `crates/yomu-shared/src/lib.rs`
- Modify: `crates/yomu-app/src/main.rs`, `crates/yomu-app/src/actions.rs`, `crates/yomu-app/src/assets.rs`, `crates/yomu-app/src/logging.rs`
- Modify: `scripts/check.ps1`, `scripts/package.ps1`, `scripts/build-installer.ps1`, `scripts/installer.iss`, `.github/workflows/ci.yml`, `AGENTS.md`

**Interfaces:**
- Produces: Workspace crates `yomu-core`, `yomu-shared`, `yomu-app` (binary `yomu`), `YomuError`, `Result<T>`, and workspace dependencies `zip`, `image`, `roxmltree`, `sha2`, `tempfile`.

- [ ] **Step 1: Rename crate directories and update manifests**
  Rename `crates/desk-core` → `crates/yomu-core`, `crates/desk-shared` → `crates/yomu-shared`, `crates/desk-app` → `crates/yomu-app`. Update root `Cargo.toml` members and `[workspace.dependencies]` (including `zip = "2"`, `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }`, `roxmltree = "0.20"`, `sha2 = "0.10"`, `tempfile = "3"`). Set `[[bin]] name = "yomu"` in `crates/yomu-app/Cargo.toml`.

- [ ] **Step 2: Update core, shared, app identifiers and scripts**
  Rename `DeskError` → `YomuError` in `yomu-core`, `DeskAssets` → `YomuAssets` and `DeskApp` → `YomuApp` in `yomu-app`, `AppInfo::default()` name to `"Yomu"`, `APP_DIR_NAME` to `"yomu"`, and `actions!(yomu_app, [...])`. Update `scripts/check.ps1` boundary check from `desk-core`/`desk-shared` to `yomu-core`/`yomu-shared`, plus packaging scripts and `AGENTS.md`.

- [ ] **Step 3: Run full check script**
  Run: `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1`
  Expected: All 5 checks pass (`fmt`, `clippy`, `test`, line limit, crate boundaries).

- [ ] **Step 4: Commit**
  ```bash
  git add -A
  git commit -m "chore: reconfigure desk_rust workspace as yomu"
  ```

---

### Task 2: Library Domain Model & Natural-Sorting Scanner (`yomu-core`)

**Files:**
- Create: `crates/yomu-core/src/natural_sort.rs`
- Create: `crates/yomu-core/src/library.rs`
- Modify: `crates/yomu-core/src/lib.rs`

**Interfaces:**
- Consumes: `YomuError`, `Result<T>`
- Produces:
  - `pub enum MediaFormat { Cbz, ImageFolder, Epub, Txt, Md }`
  - `pub enum MediaKind { Comic, Book }`
  - `pub struct LibraryItem { pub id: String, pub title: String, pub path: PathBuf, pub format: MediaFormat, pub kind: MediaKind }`
  - `pub struct CategoryNode { pub name: String, pub path: PathBuf, pub subcategories: Vec<CategoryNode>, pub items: Vec<LibraryItem> }`
  - `pub struct LibraryTree { pub roots: Vec<CategoryNode> }`
  - `pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering`
  - `pub struct LibraryScanner;` with `pub fn scan(roots: &[PathBuf]) -> Result<LibraryTree>`

- [ ] **Step 1: Write failing tests for natural sort and library scanning**
  In `crates/yomu-core/src/natural_sort.rs` and `crates/yomu-core/src/library.rs` (`#[cfg(test)]`), write tests:
  - `natural_sort_orders_numeric_runs_numerically`: asserts `"Ch 2.cbz"` < `"Ch 10.cbz"` and `"page_9.png"` < `"page_10.png"`.
  - `scanner_mirrors_os_folders_and_classifies_formats`: temp dir with `Mangas/One Piece/Vol 01.cbz` and `Books/Duna.epub` produces matching `CategoryNode` hierarchy.
  - `scanner_treats_mixed_folder_with_cover_and_subdirs_as_category`: temp dir `Series/cover.jpg` + `Series/Ch 01/01.png` classifies `Series` as `CategoryNode` containing `Ch 01` (`ImageFolder`), not as an `ImageFolder` itself.
  - `scanner_ignores_hidden_and_unsupported_files`: `.DS_Store`, `.hidden/`, `notes.docx` are skipped.

- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p yomu-core`
  Expected: FAIL (modules not defined yet).

- [ ] **Step 3: Implement `natural_sort.rs` and `library.rs`**
  Implement `natural_cmp`, `MediaFormat::from_path` / `is_supported_image`, `LibraryScanner::scan` with the mixed-folder rule from the spec, and export from `yomu-core/src/lib.rs`. Keep each file under 300 lines with full doc comments.

- [ ] **Step 4: Run tests to verify they pass**
  Run: `cargo test -p yomu-core`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-core
  git commit -m "feat(core): add library domain model and OS-folder scanner"
  ```

---

### Task 3: Image Archive Reader — CBZ & Image Folders (`yomu-core`)

**Files:**
- Create: `crates/yomu-core/src/reader/mod.rs`
- Create: `crates/yomu-core/src/reader/image_archive.rs`
- Modify: `crates/yomu-core/src/error.rs`
- Modify: `crates/yomu-core/src/lib.rs`

**Interfaces:**
- Consumes: `natural_cmp`, `MediaFormat`, `YomuError`, `Result<T>`
- Produces:
  - `pub enum ReadingDirection { Ltr, Rtl, Vertical }`
  - `pub enum PageLayout { SinglePage, DoublePage, ContinuousScroll }`
  - `pub enum ZoomMode { FitWidth, FitHeight, FitPage, Original, Custom(f32) }`
  - `pub struct ImageArchiveReader` with:
    - `pub fn open(path: &Path) -> Result<Self>`
    - `pub fn page_count(&self) -> usize`
    - `pub fn page_names(&self) -> &[String]`
    - `pub fn page_bytes(&self, index: usize) -> Result<Vec<u8>>`
    - `pub fn cover_bytes(&self) -> Result<Option<Vec<u8>>>`

- [ ] **Step 1: Write failing tests in `image_archive.rs`**
  - `opens_cbz_ignores_macosx_and_xml_and_sorts_naturally`: builds a temp `.cbz` with `__MACOSX/._01.png`, `ComicInfo.xml`, `10.png`, `2.png`, `1.jpg`; asserts `page_count() == 3`, order is `["1.jpg", "2.png", "10.png"]`, and `cover_bytes()` returns `1.jpg` bytes.
  - `opens_image_folder_and_reads_pages`: temp dir with `02.webp`, `01.png`; asserts sorted order and `page_bytes(0)`.
  - `corrupted_cbz_returns_error_without_panic`: random invalid bytes in `.cbz` returns `Err(YomuError::...)`.

- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p yomu-core`
  Expected: FAIL.

- [ ] **Step 3: Implement `reader/mod.rs` and `reader/image_archive.rs`**
  Implement `ReadingDirection`, `PageLayout`, `ZoomMode` (with `Serialize`/`Deserialize`) and `ImageArchiveReader` supporting `.cbz`/`.zip` via `zip::ZipArchive` and `ImageFolder` via `std::fs::read_dir`. Add `Io` / `Archive` / `Parse` variants to `YomuError` as needed.

- [ ] **Step 4: Run tests to verify they pass**
  Run: `cargo test -p yomu-core`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-core
  git commit -m "feat(core): add ImageArchiveReader for CBZ and image folders"
  ```

---

### Task 4: Text Book Reader — EPUB, TXT & Markdown (`yomu-core`)

**Files:**
- Create: `crates/yomu-core/src/reader/text_book.rs`
- Modify: `crates/yomu-core/src/reader/mod.rs`

**Interfaces:**
- Consumes: `YomuError`, `Result<T>`
- Produces:
  - `pub enum TextBlock { Heading { level: u8, text: String }, Paragraph(String), Quote(String), ImageRef { href: String, alt: String } }`
  - `pub struct Chapter { pub title: String, pub blocks: Vec<TextBlock> }`
  - `pub struct TocEntry { pub title: String, pub chapter_index: usize }`
  - `pub struct BookMetadata { pub title: Option<String>, pub author: Option<String>, pub cover_href: Option<String> }`
  - `pub struct TextBookReader` with:
    - `pub fn open(path: &Path) -> Result<Self>`
    - `pub fn metadata(&self) -> &BookMetadata`
    - `pub fn toc(&self) -> &[TocEntry]`
    - `pub fn chapter_count(&self) -> usize`
    - `pub fn chapter(&self, index: usize) -> Result<Chapter>`
    - `pub fn resource_bytes(&self, href: &str) -> Result<Vec<u8>>`
    - `pub fn cover_bytes(&self) -> Result<Option<Vec<u8>>>`

- [ ] **Step 1: Write failing tests in `text_book.rs`**
  - `opens_minimal_epub_extracts_metadata_toc_and_blocks`: builds an in-memory/temp `.epub` zip (`mimetype`, `META-INF/container.xml`, `OEBPS/content.opf`, `OEBPS/ch1.xhtml` with `<h1>`, `<p>`, `<blockquote>`, `<img src="img.png" alt="fig"/>`); asserts title, author, 1 chapter, and parsed `TextBlock`s.
  - `opens_txt_and_markdown_files`: verifies `.txt` paragraphs and `.md` `# Heading`, `> Quote`, and paragraphs.
  - `corrupted_epub_returns_error`: invalid zip/missing `container.xml` returns `Err(YomuError::...)`.

- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p yomu-core`
  Expected: FAIL.

- [ ] **Step 3: Implement `text_book.rs`**
  Parse EPUB via `zip` + `roxmltree` (resolve relative paths from OPF directory using `Path` components normalized with forward slashes inside zip), extract clean `TextBlock`s from XHTML, and handle `.txt`/`.md` directly. Keep under 450 lines (split `epub.rs` if needed).

- [ ] **Step 4: Run tests to verify they pass**
  Run: `cargo test -p yomu-core`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-core
  git commit -m "feat(core): add TextBookReader for EPUB, TXT, and Markdown"
  ```

---

### Task 5: Persistent Settings, Reading Progress & i18n (`yomu-shared`)

**Files:**
- Create: `crates/yomu-shared/src/progress.rs`
- Modify: `crates/yomu-shared/src/settings.rs`
- Modify: `crates/yomu-shared/src/i18n.rs`
- Modify: `crates/yomu-shared/src/lib.rs`

**Interfaces:**
- Consumes: `ReadingDirection`, `PageLayout`, `Language`, `ThemeMode`, `YomuError`, `Result<T>`
- Produces:
  - `pub enum ReaderTheme { Dark, Light, Sepia }`
  - Extended `AppSettings`: `library_roots: Vec<PathBuf>`, `default_reading_direction: ReadingDirection`, `default_page_layout: PageLayout`, `reader_font_size: f32`, `reader_line_height: f32`, `reader_theme: ReaderTheme`
  - `pub enum ReadingPosition { Page(usize), Chapter { chapter_index: usize, scroll_offset: f32 } }`
  - `pub struct ReadingProgress { pub position: ReadingPosition, pub total: usize, pub completed: bool, pub last_opened_unix: u64, pub reading_direction: Option<ReadingDirection>, pub page_layout: Option<PageLayout> }`
  - `pub struct ProgressStore` with `default_location()`, `at_path(...)`, `load(&self) -> ProgressMap`, `save(&self, map: &ProgressMap) -> Result<()>`, `pub fn item_key(root: Option<&Path>, item_path: &Path) -> String`
  - Extended `Strings` in `i18n.rs` (`En` and `Pt`).

- [ ] **Step 1: Write failing tests in `settings.rs` and `progress.rs`**
  - `settings_with_library_roots_and_reader_prefs_round_trip`
  - `progress_store_round_trip_and_corrupted_fallback`
  - `item_key_uses_relative_path_when_under_root`

- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p yomu-shared`
  Expected: FAIL.

- [ ] **Step 3: Implement `progress.rs`, extend `settings.rs` and `i18n.rs`**
  Ensure `#[serde(default)]` on all structs for backwards compatibility and full doc comments (`#![warn(missing_docs)]`).

- [ ] **Step 4: Run tests to verify they pass**
  Run: `cargo test -p yomu-shared`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-shared
  git commit -m "feat(shared): add reading progress store, reader settings, and i18n"
  ```

---

### Task 6: Cover Thumbnail Cache, Theme Tokens, Assets & Actions (`yomu-app`)

**Files:**
- Create: `crates/yomu-app/src/cover_cache.rs`
- Modify: `crates/yomu-app/src/theme.rs`
- Modify: `crates/yomu-app/src/assets.rs`
- Modify: `crates/yomu-app/src/actions.rs`
- Modify: `crates/yomu-app/src/keybindings.rs`

**Interfaces:**
- Consumes: `ReaderTheme`, `ImageArchiveReader`, `TextBookReader`, `MediaFormat`
- Produces:
  - `CoverCache` (`default_location()`, `at_dir(PathBuf)`, `cached_path(item_key: &str) -> PathBuf`, `get_or_generate(item_key: &str, item_path: &Path, format: MediaFormat) -> Option<PathBuf>`)
  - `ReaderColors` in `theme.rs` for `ReaderTheme::{Dark, Light, Sepia}`
  - Embedded SVG icon constants (`ICON_FOLDER`, `ICON_BOOK`, `ICON_COMIC`, `ICON_SEARCH`, `ICON_SETTINGS`, `ICON_ARROW_LEFT`, `ICON_ARROW_RIGHT`, `ICON_CHEVRON_RIGHT`, `ICON_CHEVRON_DOWN`, `ICON_LAYOUT`)
  - Reader/library actions & keybindings (`NextPage`, `PrevPage`, `BackToLibrary`, `ToggleDirection`, `ToggleLayout`, `ZoomIn`, `ZoomOut`, `ResetZoom`, `ToggleFullscreen`).

- [ ] **Step 1: Write failing test in `cover_cache.rs`**
  - `generates_and_reuses_png_thumbnail_for_cbz`: builds a temp `.cbz` with a `400x600` PNG, calls `CoverCache::get_or_generate`, asserts a PNG thumbnail exists at `cached_path(key)` and is resized (`<= 320px` width).

- [ ] **Step 2: Run test to verify it fails**
  Run: `cargo test -p yomu-app`
  Expected: FAIL.

- [ ] **Step 3: Implement `cover_cache.rs`, `theme.rs`, `assets.rs`, `actions.rs`, `keybindings.rs`**
  Use `sha2::Sha256` for cache filenames and `image::imageops::FilterType::Triangle` for fast cover resizing.

- [ ] **Step 4: Run tests to verify they pass**
  Run: `cargo test -p yomu-app`
  Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-app
  git commit -m "feat(app): add cover thumbnail cache, reader theme tokens, icons, and actions"
  ```

---

### Task 7: `LibraryView` — Folder Sidebar, Grid & Folder Picker (`yomu-app`)

**Files:**
- Create: `crates/yomu-app/src/views/mod.rs`
- Create: `crates/yomu-app/src/views/library.rs`
- Create: `crates/yomu-app/src/components/book_card.rs`
- Modify: `crates/yomu-app/src/components/mod.rs`

**Interfaces:**
- Consumes: `LibraryTree`, `CategoryNode`, `LibraryItem`, `ProgressMap`, `CoverCache`, `Strings`
- Produces: `LibraryView` GPUI `Entity` with `scan_libraries(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>)` and an open-item event/callback `(LibraryItem, Option<PathBuf>)`.

- [ ] **Step 1: Implement `components/book_card.rs` and `views/library.rs`**
  - Sidebar rendering collapsible `CategoryNode` tree + "All" / "Recent" filters + "Add Folder" button (`cx.prompt_for_paths`).
  - Search/filter input and responsive grid of `book_card` items showing cover thumbnail (lazy-loaded via `cx.background_executor()`), title, format badge, and progress bar.
  - Empty state when `library_roots` is empty. Keep each file under 450 lines.

- [ ] **Step 2: Verify compilation and lints**
  Run: `cargo clippy -p yomu-app --all-targets -- -D warnings`
  Expected: PASS with zero warnings.

- [ ] **Step 3: Commit**
  ```bash
  git add crates/yomu-app
  git commit -m "feat(app): implement LibraryView with OS folder sidebar and cover grid"
  ```

---

### Task 8: `ReaderView` & Root App Wiring (`yomu-app`)

**Files:**
- Create: `crates/yomu-app/src/views/reader.rs`
- Create: `crates/yomu-app/src/views/reader_image.rs`
- Create: `crates/yomu-app/src/views/reader_text.rs`
- Modify: `crates/yomu-app/src/views/mod.rs`
- Modify: `crates/yomu-app/src/main.rs`

**Interfaces:**
- Consumes: `ImageArchiveReader`, `TextBookReader`, `ProgressStore`, `AppSettings`, `SettingsStore`, `LibraryView`
- Produces: `ImageReaderView`, `TextReaderView`, `ReaderView`, and wired `YomuApp` in `main.rs` with headless GPUI window test.

- [ ] **Step 1: Implement `reader_image.rs` (CBZ / ImageFolder)**
  - Background page decoding + `±2` adjacent page prefetch cache.
  - Supports `SinglePage`, `DoublePage`, `ContinuousScroll`, `Ltr`/`Rtl`/`Vertical`, `ZoomMode`, keyboard/click navigation, auto-hiding HUD, and debounced `ProgressStore` saving (including per-item `reading_direction`/`page_layout` overrides).

- [ ] **Step 2: Implement `reader_text.rs` (EPUB / TXT / MD)**
  - Centered reading column rendering `TextBlock`s (`Heading`, `Paragraph`, `Quote`, `ImageRef`), TOC drawer, font size & `ReaderTheme` (`Dark`, `Light`, `Sepia`) controls, chapter navigation, and debounced `ProgressStore` saving.

- [ ] **Step 3: Wire `ReaderView` and `YomuApp` in `main.rs` + headless test**
  - Switch cleanly between `LibraryView` and `ReaderView`, persist window bounds/settings, and update `tests::headless_window_initializes_with_temp_store` to verify `YomuApp` initializes cleanly.

- [ ] **Step 4: Run full quality gate**
  Run: `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1`
  Expected: All 5 checks pass (`fmt`, `clippy`, `test`, max 500 lines per file, crate boundaries).

- [ ] **Step 5: Commit**
  ```bash
  git add crates/yomu-app
  git commit -m "feat(app): implement ReaderView for images and books and wire YomuApp"
  ```
