## Summary

<!-- Describe what this PR changes and why. -->

## Verification Checklist

- [ ] `powershell -ExecutionPolicy Bypass -File ./scripts/check.ps1` passes (or `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`)
- [ ] All `.rs` source files remain under 500 lines
- [ ] `yomu-core` and `yomu-shared` remain free of `gpui` / UI dependencies
- [ ] New `pub` APIs in `yomu-core` and `yomu-shared` are documented
