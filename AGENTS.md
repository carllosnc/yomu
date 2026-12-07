# AGENTS.md — Yomu

Technical specifications, operational standards, and architectural guidelines for AI coding agents working in the **Yomu** repository.

---

## 1. Project Overview & Architecture

**Yomu** is a modular, cross-platform native desktop reader for books, comics, and manga written in **Rust (Edition 2024)** using **GPUI** (`gpui`).

### Core Principles
- **100% Native GPU-Accelerated GUI (Zero Webview)**: Direct rendering powered by `gpui`. Instant startup time and low memory footprint.
- **Strict Layer Separation**: Pure domain logic (`yomu-core`) is isolated from persistence/i18n (`yomu-shared`) and UI (`yomu-app`).
- **Embedded Assets**: Fonts (`Inter`, `JetBrains Mono`) and SVG icons are embedded at compile time via `gpui::AssetSource`, requiring zero external runtime asset files.

---

## 2. Cargo Workspace Structure

```text
desk_rust/
├── Cargo.toml                 # Root workspace manifest & release profiles
├── CHANGELOG.md               # Version history (Keep a Changelog)
├── RELEASING.md               # Standardized release workflow, SemVer & CI/CD guide
├── rustfmt.toml               # Formatting rules
├── assets/                    # Application icons (ICO, PNG) and fonts
├── crates/
│   ├── yomu-core/             # Pure domain models, library scanner, format readers, errors
│   ├── yomu-shared/           # Persistent TOML settings, progress store & i18n (en, pt)
│   └── yomu-app/              # Native GPUI desktop app (window, theme, actions, views)
└── scripts/                   # Icon generation, ZIP bundler, Inno Setup installer
```

### Module Responsibilities & Boundary Rules
1. **`crates/yomu-core`**:
   - Pure domain logic, error types (`YomuError`), library scanner, and format readers.
   - **MUST NOT** depend on `gpui` or OS windowing/UI crates.
2. **`crates/yomu-shared`**:
   - Cross-cutting infrastructure: persistent user settings (`SettingsStore`), reading progress (`ProgressStore`), localization (`i18n`), and config path resolution (`dirs`).
   - **MUST NOT** depend on `gpui`.
3. **`crates/yomu-app`**:
   - Manages GPUI application lifecycle, `AssetSource`, design tokens (`theme.rs`), actions/keybindings, and UI views.
   - Must never execute blocking I/O on the main UI render thread.

---

## 3. Essential Commands for Agents

```bash
# Check all workspace targets
cargo check --workspace

# Build entire workspace
cargo build --workspace

# Run all workspace unit and integration tests
cargo test --workspace

# Check formatting (strict CI requirement)
cargo fmt --all -- --check

# Format code
cargo fmt --all

# Run Clippy with warnings treated as errors (strict CI requirement)
cargo clippy --workspace --all-targets -- -D warnings

# Run all quality, test, file-size, and boundary checks in one command (Windows)
powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1

# Run the GUI application
cargo run -p yomu-app
```

---

## 4. Coding Standards & Rust Guidelines

- **Rust Edition**: `2024`.
- **Workspace Dependencies**: Declare shared dependencies in root `Cargo.toml` under `[workspace.dependencies]` and reference them in member crates with `{ workspace = true }`.
- **Documentation**: `desk-core` and `desk-shared` enable `#![warn(missing_docs)]`. Document all `pub` types, fields, variants, and functions concisely.
- **Error Handling**:
  - Use `thiserror` for library error definitions (`YomuError`).
  - Do not use `unwrap()` or `expect()` in runtime code or within the UI render loop.
- **Logging**:
  - Use `tracing` (`info!`, `warn!`, `debug!`, `error!`). Avoid raw `println!` in library crates.
- **Modularity & File Size (200–500 Lines Rule)**:
  - Keep `.rs` source files focused and under **500 lines** (enforced by CI and `scripts/check.ps1`). Split large views or components into dedicated submodules.
- **Unsafe Code**:
  - Avoid `unsafe` unless strictly required for FFI/OS integration. Every `unsafe` block must include a `// SAFETY: <justification>` comment.
  - The workspace warns on `unsafe_op_in_unsafe_fn`.
- **Cross-Platform Compatibility**:
  - Always use `std::path::Path` / `PathBuf` instead of hardcoded `/` or `\` separators.

---

## 5. How to Extend (Recipes)

Follow these established patterns when adding features:

1. **New Action & Keybinding**:
   - Declare the action in `crates/desk-app/src/actions.rs` inside `actions!(desk_app, [...])`.
   - Bind the shortcut in `crates/desk-app/src/keybindings.rs`.
   - Handle it in the view via `.on_action(cx.listener(Self::on_my_action))`.
2. **New Reusable UI Component**:
   - Add a focused module under `crates/desk-app/src/components/` (see `components/button.rs`), export it in `components/mod.rs`, and style exclusively with tokens from `theme.rs`.
3. **New Persistent Setting & Localization**:
   - Add the field with a sensible default to `AppSettings` in `crates/desk-shared/src/settings.rs` (`#[serde(default)]` preserves backwards compatibility).
   - Add localized labels to `Strings` in `crates/desk-shared/src/i18n.rs` for both `Language::En` and `Language::Pt`.
4. **New Embedded SVG Icon**:
   - Define `pub const ICON_NAME: &str = "icons/name.svg";` and add its inline `<svg ...>` markup to `embedded_svg()` in `crates/desk-app/src/assets.rs`.
   - Render it with `assets::icon(ICON_NAME, size_px, color)`.
