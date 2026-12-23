# Architecture

How wedi is put together. Vocabulary: [glossary.md](glossary.md). Bindings: [KEYMAP.md](KEYMAP.md).
Flags: [CLI.md](CLI.md).

## Workspace

| Crate | Path | Role |
|---|---|---|
| `wedi` | `src/` | The editor binary: argument parsing, editor loop, dialogs, help panel |
| `wedi-core` | `crates/wedi-core/` | Reusable editor primitives; no knowledge of the binary |

`wedi-widget` (a separate embedding crate up to v0.10.0) was folded into `wedi-core`, and its
unused `EditorConfig` and `ScreenLayout` were then removed (backlog B20, B21).

`examples/basic_usage.rs` shows `wedi-core` used standalone.

### `wedi` (binary)

| File | Holds |
|---|---|
| `main.rs` | `Args::parse` (pico-args), encoding resolution, theme/language selection, startup |
| `editor.rs` | `Editor`: main loop, `Command` execution, **Search mode**, **Selection mode**, clipboard routing, highlight scheduling |
| `dialog.rs` | Single-line **Dialog** prompts and confirm |
| `help.rs` | `get_help_sections`, `get_about_entries` — one source for the **Help panel** and `--help` |

### `wedi-core` modules

| Module | Key types | Role |
|---|---|---|
| `buffer` | `RopeBuffer`, `History`, `Action`, `EncodingConfig`, `parse_encoding_label` | Rope text storage, file I/O with encoding, undo/redo |
| `cursor` | `Cursor` | Logical cursor position |
| `view` | `View`, `LineLayout`, `SearchHighlight` | Rendering, **Visual line** layout, scrolling by visual line (`offset_row` + `offset_visual`), line numbers, **Display mode** |
| `keymap` | `Command`, `Keymap`, `handle_key_event` | Key event → **Command**; `Keymap` supports custom `bind` / `bind_selection` for embedders |
| `search` | `Search` | Query and match list |
| `comment` | `CommentHandler` | Comment prefix by file type |
| `clipboard` | `ClipboardManager` | **System clipboard**: Win32 API on Windows, pbcopy/pbpaste on macOS, wl-copy/wl-paste then xclip on Linux |
| `highlight` | `HighlightEngine`, `HighlightCache`, `LineState` | syntect engine, parser checkpoints and per-line ANSI cache (feature-gated) |
| `terminal` | `Terminal`, `InputEvent` | crossterm wrapper: raw mode, bracketed paste, size |
| `utils` | `ansi_slice`, `line_wrapper` | Width-aware slicing of ANSI-coloured text, wrapping |

## Cargo features

| Feature | Crates | Default | Effect |
|---|---|---|---|
| `syntax-highlighting` | `wedi`, `wedi-core` | on in `wedi` | syntect + bundled syntax set, Ctrl+T, `--theme`/`--language` flags |

`cargo build --no-default-features` must compile.

The release profile (root `Cargo.toml` `[profile.release]`) optimizes for size: `opt-level = "z"`,
LTO, `strip`.

## Flows

**Startup.** `Args::parse` → resolve `EncodingConfig` → `RopeBuffer` loads the file (encoding
detected unless given) → `HighlightEngine` picks syntax by extension, special filename, or
`--language` → `Editor::run`.

**Main loop.** Render (`View::render` with the highlight cache and `SearchHighlight`) → read
`InputEvent` (key or bracketed paste) → `handle_key_event` → execute the `Command` → scroll to
keep the cursor visible. Any buffer-modifying command exits **Search mode** and invalidates the
affected layout and highlight caches.

**Undo.** `History` keeps undo and redo stacks of groups of `Action`s (position + text), capped at
`max_size` groups. `Editor::handle_command` wraps each **Command** in `RopeBuffer::begin_group` /
`end_group`, so one command undoes in one step; consecutive single-character inserts merge into the
previous group until a new word starts. Each group has an id; the save point records the top id, and
Undo/Redo clear `[modified]` when they return to it. A new edit clears the redo stack.

**Terminal safety.** Everything printed from a file, path, message or prompt goes through
`utils::push_visible`: tabs become spaces, control characters become symbols (`ESC` → `␛`), so
content can't run terminal commands. Only the display changes; the buffer keeps the bytes.

**Syntax highlighting.** `HighlightCache::highlight_rows` saves the syntect parser state
(`LineState`) every `CHECKPOINT_INTERVAL` (64) lines and resumes from the nearest checkpoint above
the viewport, so multi-line comments and strings are right at any scroll position. If reaching the
viewport takes longer than `HIGHLIGHT_BUDGET` (`highlight_rows_within` returns `None`), the frame is drawn
without color; `Editor::highlight_until_input` parses on until input arrives, or redraws when done. Highlighted lines
are cached as ANSI strings near the viewport. Every `RopeBuffer` edit (including Undo/Redo and
reload) records the first changed row; `Editor::get_highlighted_lines` takes it
(`take_changed_from`) before each render and calls `invalidate_from`, the only invalidation path.
Lines over `MAX_HIGHLIGHT_LINE_BYTES` (10,000) are shown without color and skipped by the parser, so
a comment or string opened inside one does not carry over to the next line.

**Save.** `RopeBuffer` encodes the rope with the save encoding (`encoding_rs`). `write_atomic`
writes a new temp file beside the target, copies the target's owner, group and permissions, and renames
it over the target. The temp file is created exclusively, so an existing path or symlink is never opened.
If creating the temp file or the rename is refused, or the owner can't be kept, `write_in_place` writes
into the target instead; any other error, such as a full disk, fails the save and leaves the target alone.
The buffer remembers the file's size and modification time from the last load or save; if they
differ at Ctrl+S (`changed_on_disk`), or decoding was lossy, the first press only warns.

## Adding a feature

| Change | Goes in |
|---|---|
| Core editing behavior | `wedi-core` |
| Config option | CLI flag in `src/main.rs` (`Args::parse`), passed to `Editor::new` |
| Key binding | `Command` enum and `handle_key_event` (`wedi-core` `keymap`) |
| UI wiring | `Command` execution in `src/editor.rs` |

## Assets

`crates/wedi-core/assets/syntaxes.bin` — bat's serialized syntax set (219 syntaxes; MIT / Apache-2.0),
byte-identical to `assets/syntaxes.bin` at bat tag `v0.26.0` (git blob `3e3ab9708975`),
embedded via `include_bytes!` in `highlight::engine`.
