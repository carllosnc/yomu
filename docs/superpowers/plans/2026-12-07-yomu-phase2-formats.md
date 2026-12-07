# Yomu Phase 2 Formats Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add self-contained support for `.pdf` (`hayro`) and all common comic/manga archive formats (`.cbr` via `unrar`, `.cb7` via `sevenz-rust`, `.cbt` via `tar`) to Yomu.

**Architecture:** `yomu-core` extends `MediaFormat`, `ImageArchiveReader` (`.cbr`/`.cb7`/`.cbt`), and adds `PdfReader` (`hayro`). `yomu-app` updates `CoverCache`, `book_card` badges, and `ImageReaderView` (`PageSource::Archive` | `PageSource::Pdf`) with zero external runtime DLLs.

**Tech Stack:** Rust Edition 2024, `hayro` (`0.9`), `unrar` (`0.5`), `sevenz-rust` (`0.6`), `tar` (`0.4`), GPUI `0.2.2`.

**Spec:** [2026-12-07-yomu-phase2-formats-design.md](file:///d:/Projects/open/yomu/docs/superpowers/specs/2026-12-07-yomu-phase2-formats-design.md)

## Global Constraints

- Same as Phase 1: zero `gpui` in `yomu-core`/`yomu-shared`, max 500 lines per `.rs` file, `#![warn(missing_docs)]` on `yomu-core`/`yomu-shared`, no `unwrap()`/`expect()` in runtime code, `scripts/check.ps1` must pass.

## Review Focus

- Corrupted/encrypted `.cbr`, `.cb7`, `.cbt`, or `.pdf` files return `Err(YomuError::...)` without panicking.
- Mixed folders containing `.pdf`/`.cbr`/`.cb7`/`.cbt` alongside `cover.jpg` remain `CategoryNode`.
- `__MACOSX/` and hidden dotfiles inside `.cbr`/`.cb7`/`.cbt` are ignored.
- PDF pages with non-zero rotation/cropbox or out-of-bounds indices behave safely.

---

### Task 1: Add Phase 2 Dependencies & Extend `MediaFormat` / `LibraryScanner` (`yomu-core`)

**Files:**
- Modify: `Cargo.toml`, `crates/yomu-core/Cargo.toml`, `crates/yomu-core/src/library.rs`

- [ ] **Step 1: Add `hayro`, `unrar`, `sevenz-rust`, `tar` to `Cargo.toml` and `crates/yomu-core/Cargo.toml`**
- [ ] **Step 2: Write failing test `scanner_recognizes_cbr_cb7_cbt_and_pdf` in `crates/yomu-core/src/library.rs`**
- [ ] **Step 3: Run `cargo test -p yomu-core` to verify RED**
- [ ] **Step 4: Add `MediaFormat::{Cbr, Cb7, Cbt, Pdf}` and update `from_path`/`kind` in `library.rs`**
- [ ] **Step 5: Run `cargo test -p yomu-core` to verify GREEN and commit**

---

### Task 2: Extend `ImageArchiveReader` for `.cbr`, `.cb7`, and `.cbt` (`yomu-core`)

**Files:**
- Modify: `crates/yomu-core/src/reader/image_archive.rs`

- [ ] **Step 1: Write failing tests for `.cbt`, `.cb7`, and corrupted `.cbr` in `image_archive.rs`**
- [ ] **Step 2: Run `cargo test -p yomu-core` to verify RED**
- [ ] **Step 3: Implement `Cbr` (`unrar`), `Cb7` (`sevenz-rust`), and `Cbt` (`tar`) in `ImageArchiveReader`**
- [ ] **Step 4: Run `cargo test -p yomu-core` + `clippy` to verify GREEN and commit**

---

### Task 3: Implement `PdfReader` with `hayro` (`yomu-core`)

**Files:**
- Create: `crates/yomu-core/src/reader/pdf.rs`
- Modify: `crates/yomu-core/src/reader/mod.rs`, `crates/yomu-core/src/lib.rs`

- [ ] **Step 1: Write failing tests for minimal valid `.pdf` rendering and corrupted `.pdf` error in `pdf.rs`**
- [ ] **Step 2: Run `cargo test -p yomu-core` to verify RED**
- [ ] **Step 3: Implement `RenderedPage` and `PdfReader` using `hayro`**
- [ ] **Step 4: Run `cargo test -p yomu-core` + `clippy` to verify GREEN and commit**

---

### Task 4: Wire `CoverCache`, `book_card`, and `ImageReaderView` (`yomu-app`)

**Files:**
- Modify: `crates/yomu-app/src/cover_cache.rs`, `crates/yomu-app/src/components/book_card.rs`, `crates/yomu-app/src/views/reader_image.rs`

- [ ] **Step 1: Write failing test `generates_png_thumbnail_for_pdf` in `cover_cache.rs`**
- [ ] **Step 2: Run `cargo test -p yomu-app` to verify RED**
- [ ] **Step 3: Update `CoverCache`, `book_card` badges, and `ImageReaderView` (`PageSource::Archive` | `PageSource::Pdf`)**
- [ ] **Step 4: Run `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1` and commit**
