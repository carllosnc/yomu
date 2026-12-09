# Release Guide & Procedure — Yomu

This document defines the official, standardized release workflow for **Yomu**. All contributors and AI agents must adhere strictly to these procedures when preparing, verifying, and publishing releases.

---

## 1. Release Lifecycle & Architecture

The publishing process follows five sequential phases:

```text
[1. Verification & Tests] ➔ [2. PR & Merge to Main] ➔ [3. Version Bump & Changelog] ➔ [4. Local Packaging] ➔ [5. Git Tag & CI/CD]
```

CI/CD on **GitHub Actions** (`.github/workflows/release.yml`) triggers automatically on any tag matching the semantic pattern `v*` (e.g. `v0.1.0`), compiling and publishing checksummed release bundles for Windows and Linux.

---

## 2. Branching & PR Strategy for Releases

1. **Working Branches**: Release preparation work (code refinement, documentation updates) should occur on a dedicated branch (e.g., `release/v0.1.0` or `release/vX.Y`).
2. **Merge Requirement**: The branch **MUST** be submitted via Pull Request and merged into `main` **before** creating any release tag.
3. **Never Tag Unmerged Branches**: Official release tags must always point to a commit on `main`. Tagging unmerged feature or release branches is strictly prohibited.

---

## 3. Strict Semantic Versioning (SemVer) & Tag Syntax

The project adheres to [Semantic Versioning (SemVer 2.0.0)](https://semver.org/).

### Tag Format
- **Allowed**: `v<MAJOR>.<MINOR>.<PATCH>` (e.g., `v0.1.0`, `v0.1.1`, `v1.0.0`).
- **Prohibited**: Irregular or shorthand forms such as `v.01`, `v0.1`, `release-0.1`, or `0.1.0`.

> [!IMPORTANT]
> GitHub Actions workflows and Inno Setup installer scripts rely on the exact tag format `vX.Y.Z` to construct file names (`desk-rust-v0.1.0-windows-x86_64.zip`, `desk-rust-v0.1.0-windows-x86_64-setup.exe`). Using irregular tag names will break package generation or create inconsistent download URLs.

---

## 4. Pre-Release Quality Gates

All checks must pass with zero errors and zero warnings before proceeding:

### 4.1 Automated Tests
```powershell
cargo test --workspace
```
*Requirement:* All unit and integration tests must pass (`0 failed`).

### 4.2 Strict Clippy Lints
```powershell
cargo clippy --workspace --all-targets -- -D warnings
```
*Requirement:* Zero warnings allowed. All warnings are treated as errors.

### 4.3 Code Formatting
```powershell
cargo fmt --all -- --check
```
*Requirement:* Code must strictly match the Rustfmt standard.

---

## 5. Version Bump & Documentation Standards

When preparing a new release:

1. **`Cargo.toml` (Workspace Root)**:
   Update `version` under `[workspace.package]`:
   ```toml
   [workspace.package]
   version = "0.1.0"
   ```

2. **`CHANGELOG.md`**:
   Document changes grouped under standard [Keep a Changelog](https://keepachangelog.com/) sections:
   - `### Added`: New capabilities and features.
   - `### Changed`: Changes in existing functionality or UI improvements.
   - `### Fixed`: Bug fixes and stability improvements.
   - `### Security`: Vulnerability patches or hardening.

---

## 6. Local Packaging Verification (Smoke Test)

Before tagging, verify that build scripts produce valid artifacts:

### 6.1 Portable Bundle (.zip)
```powershell
powershell -ExecutionPolicy Bypass -File ./scripts/package.ps1
```
*Output:* `dist/desk-rust-vX.Y.Z-windows-x86_64.zip` and `.sha256`.

### 6.2 Windows Installer (.exe)
```powershell
powershell -ExecutionPolicy Bypass -File ./scripts/build-installer.ps1
```
*Output:* `dist/desk-rust-vX.Y.Z-windows-x86_64-setup.exe` and `.sha256`.

### 6.3 Manual Smoke Test Checklist
- [ ] Application launches cleanly from the unpacked portable directory.
- [ ] Embedded fonts and SVG icons render without missing asset warnings.
- [ ] Settings persist cleanly across restarts.
- [ ] Installer wizard renders brand icon and completes installation/uninstallation cleanly.

---

## 7. Official Publishing Workflow

Once `main` is updated and verified:

### 7.1 Create Annotated Git Tag
```bash
git tag -a v0.1.0 -m "Desk Rust v0.1.0 — Initial Release"
```

### 7.2 Push Tag to GitHub
```bash
git push origin v0.1.0
```

---

## 8. GitHub Actions Automated Pipeline & Asset Verification

Pushing the tag triggers `.github/workflows/release.yml`:

1. **Quality Gate (`validate`)**: Runs `cargo fmt`, `cargo clippy`, and `cargo test` on Ubuntu.
2. **Windows Matrix (`release-windows`)**: Builds optimized release binaries with LTO, packages `.zip`, compiles the Inno Setup installer, and uploads Windows artifacts.
3. **Linux Matrix (`release-linux`)**: Builds release binaries and packages `.tar.gz` for Linux x86_64.
4. **macOS Matrix (`release-macos`)**: Builds release binaries and packages `.tar.gz` for macOS.
5. **Release Verification**:
   Verify all 8 release assets on GitHub Releases:
   - `desk-rust-vX.Y.Z-windows-x86_64-setup.exe` + `.sha256`
   - `desk-rust-vX.Y.Z-windows-x86_64.zip` + `.sha256`
   - `desk-rust-vX.Y.Z-linux-x86_64.tar.gz` + `.sha256`
   - `desk-rust-vX.Y.Z-macos-<arch>.tar.gz` + `.sha256`
6. **Publish**: Edit the GitHub Release notes to paste the relevant entry from `CHANGELOG.md` and publish.
