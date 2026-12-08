# Quote Image Generation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Allow readers to select text in PDF, EPUB, TXT, and MD books, right-click to choose **Generate Quote Image**, and preview/export a styled 1080×1350 PNG quote card with book title, author, and format-appropriate location (page and/or chapter).

**Architecture:** `yomu-core::quote_card` renders 1080×1350 RGBA/PNG quote cards purely in Rust using `ab_glyph` + `image` with font bytes supplied by `yomu-app`. `TextReaderView` gains a dedicated `reader_text_selection` submodule for mouse-drag text selection and `Ctrl+C` copy, matching `PdfSelectionState`. Both `ImageReaderView` (PDF) and `TextReaderView` open a shared floating `context_menu` on right-click and launch a `QuoteModal` that renders presets on a background executor and exports PNGs.

**Tech Stack:** Rust (Edition 2024), `gpui = "0.2.2"`, `image = "0.25"`, `ab_glyph = "0.2"`, `yomu-core`, `yomu-shared`, `yomu-app`.

**Spec:** [2026-12-08-quote-image-design.md](file:///d:/Projects/open/yomu/docs/superpowers/specs/2026-12-08-quote-image-design.md)

## Global Constraints

- Rust Edition `2024`; workspace dependencies declared in root `Cargo.toml` under `[workspace.dependencies]`.
- `yomu-core` and `yomu-shared` MUST NOT depend on `gpui` or OS windowing crates, and enable `#![warn(missing_docs)]`.
- Keep every `.rs` file under **500 lines** (enforced by `scripts/check.ps1`).
- Never use `unwrap()` or `expect()` in runtime code or the UI render loop; never run blocking I/O or heavy rasterization on the main UI render thread.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` must all pass.

## Review Focus

- **Empty or whitespace-only quote input:** `render_quote_card` must return `Err(YomuError::InvalidState(...))` instead of rendering a blank card or panicking (tested in Task 1).
- **Very long quote selection (e.g. 1,500+ chars):** `render_quote_card` must scale font size down and truncate cleanly with `...` inside card bounds without overflowing or panicking (tested in Task 1).
- **Non-ASCII / Portuguese accented characters and long unbroken words:** Word-wrapping and `ab_glyph` glyph lookup must handle UTF-8 accented characters and single words wider than the text column without infinite loops or panics (tested in Task 1).
- **Missing optional metadata (no author, no chapter, or no page):** Footer must omit missing fields cleanly without dangling separators like `— ` or `• ` (tested in Task 1).
- **Chapter switch or empty click while text is selected in `TextReaderView`:** Selection state and any open context menu must clear on chapter navigation or empty click without panicking on stale block indices (tested in Task 3).

---

### Task 1: Pure-Rust Quote Card Renderer (`yomu-core::quote_card`)

**Files:**
- Modify: `Cargo.toml` (add `ab_glyph = "0.2"` to `[workspace.dependencies]`)
- Modify: `crates/yomu-core/Cargo.toml` (add `ab_glyph.workspace = true`, `image.workspace = true`)
- Create: `crates/yomu-core/src/quote_card.rs`
- Modify: `crates/yomu-core/src/lib.rs` (export `quote_card` module and public types)

**Interfaces:**
- Produces:
  - `yomu_core::QuoteCardStyle` (`Light`, `Dark`, `Sepia`)
  - `yomu_core::QuoteLocation` (`pub page: Option<usize>`, `pub chapter: Option<String>`, `pub page_label: String`, `pub chapter_label: String`)
  - `yomu_core::QuoteCardInput` (`pub quote: String`, `pub book_title: String`, `pub author: Option<String>`, `pub location: QuoteLocation`, `pub style: QuoteCardStyle`)
  - `yomu_core::QuoteCardImage` (`pub width: u32`, `pub height: u32`, `pub rgba: Vec<u8>`, `pub fn encode_png(&self) -> Result<Vec<u8>>`)
  - `yomu_core::render_quote_card(input: &QuoteCardInput, regular_font: &[u8], bold_font: &[u8]) -> Result<QuoteCardImage>`

- [ ] **Step 1: Add `ab_glyph` and `image` dependencies**

Add `ab_glyph = "0.2"` to root `Cargo.toml` `[workspace.dependencies]`, and add `ab_glyph.workspace = true` and `image.workspace = true` to `crates/yomu-core/Cargo.toml`.

- [ ] **Step 2: Write failing unit tests in `crates/yomu-core/src/quote_card.rs`**

Include tests using `include_bytes!("../../../assets/fonts/Inter-Regular.ttf")` and `Inter-Bold.ttf`:
- `renders_light_dark_sepia_cards_and_encodes_png`: renders 1080×1350 RGBA (`rgba.len() == 1080 * 1350 * 4`) for all three `QuoteCardStyle` variants and verifies `encode_png()` starts with PNG magic `[137, 80, 78, 71]`.
- `rejects_empty_or_whitespace_quote`: asserts `render_quote_card` returns `Err` for `""` and `"   \n\t "`.
- `handles_long_quote_and_unbroken_word_without_panic`: renders a 2,000-char quote and a 120-char unbroken word, asserting `Ok` and `1080x1350` output.
- `handles_utf8_accents_and_missing_metadata`: renders Portuguese accented quote (`"A leitura é uma fonte inesgotável de descobertas — e café."`) with `author: None`, `page: None`, `chapter: None`, asserting `Ok`, and tests `format_location` omits dangling separators when fields are `None`.

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test -p yomu-core quote_card`
Expected: FAIL (module `quote_card` not yet defined).

- [ ] **Step 4: Implement `crates/yomu-core/src/quote_card.rs` and export in `crates/yomu-core/src/lib.rs`**

Implement `QuoteCardStyle`, `QuoteLocation`, `QuoteCardInput`, `QuoteCardImage`, and `render_quote_card` with:
- Fixed `1080 × 1350` canvas.
- Alpha-blended rounded card / accent bar, decorative opening quotation mark, word-wrapped quote body (auto-scaling font size across tiers e.g. 46px → 38px → 32px, truncating with `...` if exceeding max lines), horizontal divider, bold book title, optional author, and formatted location (`Page 42`, `Chapter 3 — Title`, or both joined by ` • `).
- Document all `pub` items to satisfy `#![warn(missing_docs)]`.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p yomu-core quote_card`
Expected: PASS (all 4 tests pass).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml crates/yomu-core/Cargo.toml crates/yomu-core/src/quote_card.rs crates/yomu-core/src/lib.rs
git commit -m "feat(core): add pure-rust quote card image renderer"
```

---

### Task 2: Localization Strings (`yomu-shared::i18n`)

**Files:**
- Modify: `crates/yomu-shared/src/i18n.rs`

**Interfaces:**
- Produces: fields on `yomu_shared::Strings`:
  - `copy_text: &'static str`
  - `generate_quote_image: &'static str`
  - `quote_card_title: &'static str`
  - `quote_style_light: &'static str`
  - `quote_style_dark: &'static str`
  - `quote_style_sepia: &'static str`
  - `save_png: &'static str`
  - `copy_image: &'static str`
  - `close_label: &'static str`
  - `page_label: &'static str`
  - `chapter_label: &'static str`
  - `quote_saved: &'static str`

- [ ] **Step 1: Write failing test in `crates/yomu-shared/src/i18n.rs`**

Extend `strings_exist_for_all_languages` (or add `quote_strings_exist_for_all_languages`) asserting all new `Strings` fields are non-empty in both `Language::En` and `Language::Pt` and `en.generate_quote_image != pt.generate_quote_image`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p yomu-shared i18n`
Expected: FAIL (fields not defined on `Strings`).

- [ ] **Step 3: Add documented fields and `En`/`Pt` values to `Strings` in `crates/yomu-shared/src/i18n.rs`**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p yomu-shared i18n`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/yomu-shared/src/i18n.rs
git commit -m "feat(shared): add English and Portuguese strings for quote cards"
```

---

### Task 3: Text Selection & Copy in `TextReaderView`

**Files:**
- Create: `crates/yomu-app/src/views/reader_text_selection.rs`
- Modify: `crates/yomu-app/src/views/mod.rs`
- Modify: `crates/yomu-app/src/views/reader_text.rs`
- Modify: `crates/yomu-app/src/views/reader.rs`

**Interfaces:**
- Consumes: `yomu_core::TextBlock`
- Produces:
  - `TextSelectionState` in `reader_text_selection.rs` with `begin_drag`, `update_drag`, `end_drag`, `clear`, `selected_text(&self) -> Option<String>`, `is_block_selected(&self, idx: usize) -> bool` (or character-level highlight range per block).
  - `TextReaderView::copy_selection(&mut self, cx: &mut Context<Self>)` and `TextReaderView::selected_text(&self) -> Option<String>` wired into `ReaderView::copy_selection`.

- [ ] **Step 1: Write failing unit tests in `crates/yomu-app/src/views/reader_text_selection.rs`**

Test `TextSelectionState`:
- `selects_range_within_single_block_and_across_blocks`: tests forward and backward drag across `Vec<String>` block texts and verifies `selected_text()`.
- `clears_selection_on_chapter_reset_without_panic`: verifies `clear()` and out-of-bounds block indices return `None` safely.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p yomu-app reader_text_selection`
Expected: FAIL (module not defined).

- [ ] **Step 3: Implement `reader_text_selection.rs` and integrate into `reader_text.rs` and `reader.rs`**

Implement character-level or block-level selection tracking using GPUI `Bounds<Pixels>` / `TextLayout` (or `InteractiveText` / mouse position mapping per block) with visual highlight background, `Ctrl+C` support via `ReaderView::copy_selection`, and clearing selection on `load_chapter`. Keep `reader_text.rs` under 500 lines.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p yomu-app reader_text_selection`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/yomu-app/src/views/reader_text_selection.rs crates/yomu-app/src/views/mod.rs crates/yomu-app/src/views/reader_text.rs crates/yomu-app/src/views/reader.rs
git commit -m "feat(app): add text selection and copy to text reader"
```

---

### Task 4: Reusable Floating Context Menu Component

**Files:**
- Create: `crates/yomu-app/src/components/context_menu.rs`
- Modify: `crates/yomu-app/src/components/mod.rs`

**Interfaces:**
- Produces:
  - `ContextMenuItem` (`pub id: &'static str`, `pub label: SharedString`)
  - `ContextMenuState` (`pub position: Point<Pixels>`)
  - `context_menu(position: Point<Pixels>, copy_label: &str, quote_label: &str, on_copy: ..., on_quote: ..., on_dismiss: ...) -> impl IntoElement`

- [ ] **Step 1: Implement `crates/yomu-app/src/components/context_menu.rs` and export in `components/mod.rs`**

Render a full-window transparent backdrop (dismisses on left/right click) with an absolutely positioned menu card at `position` (clamped or offset cleanly) styled with `theme.rs` tokens, showing **Copy** and **Generate Quote Image** buttons.

- [ ] **Step 2: Verify compilation**

Run: `cargo check -p yomu-app`
Expected: PASS with no warnings.

- [ ] **Step 3: Commit**

```bash
git add crates/yomu-app/src/components/context_menu.rs crates/yomu-app/src/components/mod.rs
git commit -m "feat(app): add floating context menu component"
```

---

### Task 5: Quote Preview & Export Modal + Embedded Font Accessor

**Files:**
- Modify: `crates/yomu-app/src/assets.rs` (add `pub fn quote_fonts() -> (&'static [u8], &'static [u8])`)
- Create: `crates/yomu-app/src/views/quote_modal.rs`
- Modify: `crates/yomu-app/src/views/mod.rs`

**Interfaces:**
- Consumes: `yomu_core::{QuoteCardImage, QuoteCardInput, QuoteCardStyle, render_quote_card}`, `assets::quote_fonts`, `yomu_shared::Strings`
- Produces:
  - `QuoteModal` GPUI `Entity` / view with `QuoteModal::new(input: QuoteCardInput, strings: Strings, cx: &mut Context<Self>)` and `QuoteModalCloseEvent`.

- [ ] **Step 1: Add `quote_fonts()` to `crates/yomu-app/src/assets.rs`**

Return `(INTER_REGULAR, INTER_BOLD)`.

- [ ] **Step 2: Implement `crates/yomu-app/src/views/quote_modal.rs` and export in `views/mod.rs`**

- Renders `QuoteCardImage` into an `Arc<gpui::RenderImage>` on `cx.background_executor()` whenever opened or when the user switches between `Light`, `Dark`, and `Sepia` presets.
- **Save PNG** button opens `cx.prompt_for_new_path` (or OS save dialog) and writes `encode_png()` bytes off the UI thread, displaying a brief saved confirmation (`strings.quote_saved`).
- **Copy Image** button copies to clipboard if supported by `gpui = "0.2.2"` (otherwise omit or disable cleanly — check `gpui::ClipboardItem` methods during compilation).
- **Close** button and `Escape` key emit `QuoteModalCloseEvent`.

- [ ] **Step 3: Verify compilation**

Run: `cargo check -p yomu-app`
Expected: PASS with no warnings.

- [ ] **Step 4: Commit**

```bash
git add crates/yomu-app/src/assets.rs crates/yomu-app/src/views/quote_modal.rs crates/yomu-app/src/views/mod.rs
git commit -m "feat(app): add quote card preview and PNG export modal"
```

---

### Task 6: Wire Context Menu & Quote Modal into PDF and Text Readers

**Files:**
- Modify: `crates/yomu-app/src/views/pdf_overlay.rs` (handle `MouseButton::Right` when `selected_text().is_some()`)
- Modify: `crates/yomu-app/src/views/reader_image.rs` (host `context_menu` + `QuoteModal`, build `QuoteCardInput` with `book_title`, `page: Some(current_page + 1)`, `chapter: None`)
- Modify: `crates/yomu-app/src/views/reader_text.rs` (handle `MouseButton::Right` when text selected, host `context_menu` + `QuoteModal`, build `QuoteCardInput` with `book_title`, `author`, `page: None`, `chapter: Some(...)`)

**Interfaces:**
- Consumes: `context_menu` (Task 4), `QuoteModal` (Task 5), `QuoteCardInput` / `QuoteLocation` (Task 1), `Strings` (Task 2)

- [ ] **Step 1: Wire right-click context menu and `QuoteModal` in `pdf_overlay.rs` and `reader_image.rs`**

On `MouseButton::Right` down in `pdf_overlay.rs`: if `pdf_selection.selected_text()` is `Some(_)`, store `context_menu_pos = Some(ev.position)` on `ImageReaderView`. Clicking **Copy** calls `copy_selection(cx)`; clicking **Generate Quote Image** opens `QuoteModal` with `page: Some(self.current_page + 1)` and `chapter: None` (or PDF outline title if `hayro` exposes it).

- [ ] **Step 2: Wire right-click context menu and `QuoteModal` in `reader_text.rs`**

On `MouseButton::Right` down in `reader_text.rs`: if `selection.selected_text()` is `Some(_)`, store `context_menu_pos = Some(ev.position)`. Clicking **Copy** calls `copy_selection(cx)`; clicking **Generate Quote Image** opens `QuoteModal` with `author: self.reader.as_ref().and_then(|r| r.metadata().author.clone())`, `page: None`, and `chapter: self.chapter.as_ref().map(|c| c.title.clone())`.

- [ ] **Step 3: Run full quality & verification suite**

Run: `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1`
Expected: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, file-size (<500 lines), and crate-boundary checks all PASS.

- [ ] **Step 4: Commit**

```bash
git add crates/yomu-app/src/views/pdf_overlay.rs crates/yomu-app/src/views/reader_image.rs crates/yomu-app/src/views/reader_text.rs
git commit -m "feat(app): wire quote image generation into PDF and text readers"
```
