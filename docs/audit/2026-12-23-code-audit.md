# Code audit (2026-12-23)
Status: Open — findings are BACKLOG B37–B48

Whole-codebase audit at `fae0146` (v0.10.2 plus docs and a workflow fix). Most of `src/editor.rs`,
`view.rs` and `rope_buffer.rs` changed after the
[2026-12-19 audit](2026-12-19-code-audit.md), so this one reads the current code from scratch and
looks for wrong behavior rather than re-checking B3–B35. Evidence is file + symbol, never a line number.

## Method

- Read all non-test Rust code except most of `src/help.rs` (help text), plus both workflows and
  `docs/reference/CLI.md`.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` and
  `cargo test --workspace` (108 passed) are clean; `cargo test --no-default-features` passes (89).
  `cargo audit`: only the accepted `bincode` notice. `cargo llvm-cov --workspace`: 78.4% of lines.
- Each finding marked **Reproduced** was run on the release binary on macOS with
  [`2026-12-23-code-audit/probe.py`](2026-12-23-code-audit/probe.py) `<probe name>`.
  **From code** means read, not run. Windows and Linux were not run.

## Summary

The base is healthy: checks are green, no advisory needs action, and clippy reports no function over
its complexity limit. The problems are in how features combine: state left over from one command
changes what the next one does, and encoding choices are ignored without a message.

| Priority | Count | Findings |
|---|---|---|
| P0 crash or corruption with no user action | 0 | |
| P1 wrong result in normal use | 3 | B37, B38, B39 |
| P2 data or metadata loss in rarer cases, hardening | 5 | B40, B41, B42, B43, B48 |
| P3 polish, speed, cleanup | 4 | B44, B45, B46, B47 |

Effort: S = one function and a test; M = several functions, or a design choice; L = none here.

## P1

### B37 A selection survives Go to line and Find, so the next key deletes far-away text
- **Where:** `Editor::go_to_line`, `Editor::jump_to_match`. `move_cursor` clears the selection; these don't.
- **Reproduced** (`stale_selection`): select line 1, Ctrl+G to line 5, type `Z`. Line 1 is replaced by
  `Z` and the cursor jumps back to it. Same after Ctrl+F.
- **Impact:** the deleted text can be off screen. Undo restores it, if noticed.
- **Fix:** clear the selection on both jumps. **Effort:** S.

### B38 A wrapped line taller than the screen can't be seen past the first screen
- **Where:** `View::scroll_if_needed` scrolls by whole logical lines (`offset_row`);
  `View::get_cursor_visual_position` clamps the cursor to the last row.
- **Reproduced** (`tall_line`): one 4,000-character line at 80×24. End, then typing `XYZ`, changes the
  file, but `XYZ` is never on screen and the cursor sits on unrelated text. Down never reveals the rest.
- **Impact:** long paragraphs (about 1,700 columns, or 850 CJK characters, at 80×24; fewer in a small
  window) are edited blind in the default mode. Workaround: Ctrl+O (single-line mode) shows it.
- **Fix:** add a visual-line offset within the top line to `View`, used by scrolling, rendering and
  cursor placement. **Effort:** M.

### B39 `-f`, `-e` and Ctrl+E are ignored when the bytes are valid UTF-8, but still set the save encoding
- **Where:** `RopeBuffer::detect_unicode` runs before `EncodingConfig::read_encoding` in
  `from_file_with_encoding`. `CLI.md` says the flag wins over detection.
- **Reproduced** (`utf16`):
  - UTF-16 without a BOM and with ASCII text is valid UTF-8 with NULs. `-f utf-16le` shows
    `h␀e␀l␀l␀o␀`, and saving encodes that again: 24 bytes become 48, and the file is ruined.
  - wedi makes such files: `-t utf-16le` on a new file writes no BOM, and wedi can't read it back.
  - `-f gbk` on a UTF-8 file shows it correctly, then saves it as GBK without saying so.
- **From code:** Ctrl+E takes the same path. ISO-2022-JP, which is all ASCII bytes, is affected too.
- **Fix:** an explicit encoding wins, except against a BOM; write a BOM for new UTF-16 files. This
  makes `-f gbk` on a UTF-8 file show wrong text, which is visible and what was asked for.
  **Effort:** S–M.

## P2

### B40 Saving drops the file's group, extended attributes and ACL, and needs a writable directory
- **Where:** `write_atomic` renames a new file over the old one and copies only the permission bits.
- **Reproduced** (`metadata`): group 12 → 20, the extended attribute and the ACL entry are gone, the
  status bar says "File saved". A writable file in a read-only directory can't be saved at all.
- **From code, not run:** the owner is lost the same way, so `sudo wedi` on another user's file would
  leave it owned by root. A single file mounted into a container can't be renamed over.
- **Fix:** restore owner and group on Unix; when that, or creating the temp file, isn't possible, write
  in place. Writing in place gives up crash safety for those files, so this is the owner's choice.
  **Decided 2026-12-23:** do this.
  **Effort:** M.

### B41 After 1,000 undo steps, unsaved text counts as saved
- **Where:** `History::push` drops the oldest group, while `History::top_id` returns 0 for an empty
  stack, the same value as `saved_id` for "never saved".
- **Reproduced** (`undo_cap`): type 1,100 words, undo everything possible. About 100 words remain,
  `[modified]` is gone, and one Ctrl+Q quits without a warning.
- **Fix:** when a group is dropped, make the save point at 0 unreachable. **Effort:** S.

### B42 Reloading with Ctrl+E keeps old search matches and the old selection
- **Where:** `Editor::apply_encoding` resets the cursor but not `search_mode` or `selection`.
- **Reproduced** (`reload_state`): search in a 40-line file, the file shrinks to 1 line on disk, Ctrl+E.
  Ctrl+P reports "Match 40/40" and puts the cursor on a row that doesn't exist. Typing goes to the end
  of the file. The selection part is from code.
- **Fix:** clear both on reload. **Effort:** S (with B37).

### B43 Form feed and other Unicode line breaks split lines, and the editor mishandles them
- **Where:** `ropey`'s default `unicode_lines` also breaks at VT, FF, NEL, U+2028, U+2029 and a lone CR.
  `Editor::line_len`, `get_selected_text` and `Cursor::line_len` only trim `\n` and `\r`.
- **Reproduced** (`formfeed`) on `one<FF>two`: End then `XY` puts the text on the next line. Copying the
  lines and pasting adds a newline after the FF that wasn't in the file. Line numbers are also higher
  than in other tools.
- **Fix:** build `ropey` without `unicode_lines` (its `cr_lines` feature decides the lone CR).
  **Effort:** S, plus a check of old-Mac files.

### B48 The release workflow gives third-party code more access than it needs
- **Where:** `.github/workflows/release.yml`.
- **From code:** `contents: write` and `actions: write` apply to every job, though only `release`
  needs the first and nothing active needs the second. `cargo install cross --git` builds whatever is
  newest that day, for three shipped targets. `softprops/action-gh-release@v1` is a movable tag (latest is
  v3.1.0). The release run doesn't run tests, and CI doesn't run tests without default features or
  `cargo audit`.
- **Seen in run 51223206846:** `checkout@v4` and `upload-artifact@v4` target Node 20, which GitHub has
  deprecated and now overrides with Node 24.
- **Fix:** write access for the `release` job only, pin `cross` and the third-party action, update the
  actions (checkout v6.0.2 or later also keeps the tag's notes, see B36), add the two CI steps.
  **Effort:** M; only a release proves it.

## P3

### B44 Ctrl shortcuts type letters in prompts
- **Where:** `LineInput::handle_key` ignores modifiers. **Reproduced** (`prompt_ctrl`): Ctrl+V, Ctrl+A,
  Ctrl+C in Search gives `vac`. **Fix:** ignore Ctrl and Alt combinations (keep AltGr); optionally make
  Ctrl+V paste. **Effort:** S.

### B45 Copying an empty selection empties the clipboard
- **Where:** `Editor::has_selection` is true when start equals end. **Reproduced** (`empty_copy`) with
  the internal clipboard; Ctrl+C uses the same code (from code). **Fix:** treat an empty selection as
  none. **Effort:** S.

### B46 Jumping to the end of a large highlighted file blocks for seconds
- **Where:** `HighlightCache::highlight_rows` parses every line from the last checkpoint.
  **Reproduced** (`big`): 100,000 lines of Rust: Ctrl+End takes 4.7 s, and 5.3 s again after an edit at
  the top. Without highlighting: 0.01 s. Typing stays at 0.01 s. **Fix:** show plain text past a limit of
  lines per frame and color it later. **Effort:** M.

### B47 Stale text and duplicate code
- `CLI.md` says the temp file is named with the pid; it has been random since B26.
- `comment.rs` and `search.rs` still start with "這個模組將在後續階段實現".
- `Editor::do_cut` repeats the line deletion in `delete_lines`; `CommentHandler::toggle_line_comment`
  repeats `is_commented`, `add_comment` and `remove_comment`.
- `Keymap::unbind` can't turn off a built-in key, and its test asserts that. `ClipboardManager::is_available`
  always returns true. Both are public API of `wedi-core`.
- `Cargo.toml` has no `rust-version`, though the code uses recent `std` functions.
- **Effort:** S.

## Test gaps

Lowest coverage: `terminal.rs` 43%, `dialog.rs` 47%, `view.rs` 47% (`View::render`). B37, B41, B42, B43
and B45 can each get a test in the existing headless harness. B38 needs one on scroll position and
cursor row, which doesn't require covering `render`.

## Suggested order

1. B37, B42, B45 together (one theme: leftover selection and search state), then B41.
2. B39, then B43: both can change a file's content.
3. B38: the largest gain in daily use, and the largest change.
4. B40 after the owner chooses the trade-off; B48 before the next release.
5. B44, B46, B47.
