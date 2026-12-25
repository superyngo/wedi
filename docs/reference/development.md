# Development

Commands, code style, testing, release steps and CI for wedi, a cross-platform minimalist
lightweight CLI text editor written in Rust. How wedi is put together (crates, modules, features,
data flows): [ARCHITECTURE.md](ARCHITECTURE.md). Vocabulary: [glossary.md](glossary.md).

## Build & Development Commands

### Building
```bash
cargo build                    # Debug build
cargo build --release          # Release build (optimized for size)
cargo build --no-default-features  # Build without syntax highlighting
```

### Running
```bash
cargo run -- <file>            # Run with a file
cargo run -- --help            # Show help
cargo run -- --debug <file>    # Run with debug output
```

### Testing
```bash
cargo test                     # Run all tests
cargo test --verbose           # Verbose test output
cargo test <test_name>         # Run a single test by name
cargo test --package wedi-core # Test specific crate
cargo test --package wedi-core -- test_utf8_file_detection  # Single test in crate
```

### Linting & Formatting
```bash
cargo fmt                      # Format code
cargo fmt -- --check           # Check formatting (CI mode)
cargo clippy                   # Run linter
cargo clippy -- -D warnings    # Treat warnings as errors (CI mode)
```

## Code Style Guidelines

### Imports
- Imports: `std` and external crates in one alphabetical block (rustfmt's order), then internal `crate::`/`super::` modules
- Use `use crate::` for internal module imports
- Prefer explicit imports over glob imports (`*`)
- Re-export commonly used types in `lib.rs` for convenience

```rust
use anyhow::{Context, Result};
use ropey::Rope;
use std::path::{Path, PathBuf};

use crate::buffer::RopeBuffer;
use crate::debug_log;
```

### Naming Conventions
- **Feature flags**: `kebab-case` (e.g., `syntax-highlighting`)

### Error Handling
- Use `anyhow::Result` for functions that can fail
- Use `anyhow::Context` to add context to errors
- Use `anyhow::bail!` for early returns with errors
- Prefer `?` operator over explicit `match` for error propagation

```rust
fn load_file(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .context("Failed to read file")?
}
```

### Documentation
- Use Chinese (Traditional) for inline comments
- Use English for public API documentation
- Module-level docs use `//!` comments
- Add `# Examples` section for complex public functions

```rust
//! wedi-core - 核心編輯器元件
//!
//! 提供文字緩衝區、游標管理、快捷鍵對映和語法高亮等基礎功能。
```

### Conditional Compilation
- Use `#[cfg(feature = "...")]` for optional features
- Use `cfg!(debug_assertions)` for debug-only code; never write to stdout/stderr while the TUI is up — log with `debug_log!` (writes to `wedi-debug.log` in the temp dir with `--debug`) or set a status-bar message
- Platform-specific code uses `#[cfg(target_os = "...")]`

```rust
#[cfg(feature = "syntax-highlighting")]
pub mod highlight;

debug_log!("Loading file: {:?}", path);
```

### Type Patterns
- Prefer explicit types over `impl Trait` in public APIs
- Use `Option<T>` for optional values, never null-like patterns

### Struct Design
- Fields should be private by default
- Use `pub(crate)` for internal visibility
- Group related fields with comments
- Use `#[allow(dead_code)]` sparingly, document why

```rust
pub struct Editor {
    buffer: RopeBuffer,
    cursor: Cursor,
    // 語法高亮（可選功能）
    #[cfg(feature = "syntax-highlighting")]
    highlight_engine: Option<HighlightEngine>,
}
```

## Testing Guidelines

### Test Structure
- Tests are inline within source files using `#[cfg(test)]` modules
- Use `tempfile::TempDir` for file system tests
- Test names follow `test_<what_is_tested>` pattern

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_utf8_file_detection() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        // ... test implementation
    }
}
```

## Adding a Feature

Where each kind of change goes (core, flags, bindings, UI wiring) is in
[ARCHITECTURE.md §Adding a feature](ARCHITECTURE.md#adding-a-feature).

## Releasing

1. Bump `[workspace.package] version` and the `wedi-core` dependency version in the root `Cargo.toml`.
2. Rename `## [Unreleased]` in `CHANGELOG.md` to `## [vX.Y.Z] - YYYY-MM-DD` and add a fresh `## [Unreleased]`.
3. Commit and push. If `release.yml` changed since the last release, run it by hand first
   (`gh workflow run release.yml`); that builds every target and publishes nothing.
4. When CI is green, tag `vX.Y.Z` and push the tag; `.github/workflows/release.yml` builds and publishes the GitHub Release.
   Its `verify-versions` job first checks the tag against both versions in `Cargo.toml`, the `wedi` and
   `wedi-core` entries in `Cargo.lock`, and the `CHANGELOG.md` heading; on a mismatch nothing is built.

## Common Patterns

### Debug Logging
```rust
use crate::debug_log;

debug_log!("Starting wedi with file: {:?}", args.file);
```

### Cache Invalidation
After modifying the buffer, call `self.view.invalidate_cache()` (or `invalidate_line()` when only one
line changed). The syntax cache needs no call; how it invalidates itself is in
[ARCHITECTURE.md §Flows](ARCHITECTURE.md#flows).

### Selection Handling
```rust
if self.has_selection() {
    self.delete_selection();
}
```

## Performance Considerations

- Avoid allocations in hot paths (rendering, key handling)
- Use `invalidate_line()` over `invalidate_cache()` when possible

## CI/CD Notes

- CI (`.github/workflows/ci.yml`) runs on pushes and PRs to `main`: `cargo fmt -- --check` on Ubuntu, then on
  Ubuntu, Windows and macOS `cargo clippy --workspace --all-targets -- -D warnings` (with and without
  `--no-default-features`) and `cargo test --workspace` (with and without `--no-default-features`), and
  `cargo audit` on Ubuntu. Run the same commands locally before committing. A new advisory can fail
  `cargo audit` without any change here; the `bincode` notice is an accepted warning and doesn't fail it.
- `release.yml` publishes on `v*.*.*` tags; a manual run only builds. Only its `release` job can write to
  the repo. `cross` and `softprops/action-gh-release` are pinned to a commit: update them on purpose.
