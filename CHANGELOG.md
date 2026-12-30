# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### 2026-12-30

- docs: fix the README install and uninstall links: the scripts are `gpinstaller.ps1` and `gpinstaller.sh`
- docs: update to repo-guides 5.13.0 (instructions v10: the pins name the pace the owner may set, `conduct.pace`; no new MUST; new SHOULD `docs.working-preferences`, `conduct.pace`)

### 2026-12-29

- docs: update to repo-guides 5.11.0 (version stamps only; no new MUST, no template hunk applies; new SHOULD `conduct.route-work`)

### 2026-12-27

- ci: pause the macOS job, because GitHub has no free macOS runners; release builds keep macOS

### 2026-12-26

- docs: update to repo-guides 5.7.1 (version stamps only; `docs.rewrite-compare` and `docs.adapted-source` apply to later changes)
- docs: older Done rows of the backlog are in `docs/plan/BACKLOG-done.md`
- docs: update to repo-guides 5.6.1 (instructions v9): facts about the host or another repo are found through the host index
- docs: a session start reads the three most recent changelog days, not the whole file (`CONTEXT.md` §Reading order)

### 2026-12-25

- docs: the seven lessons are absorbed by the skills' repo; open B51 (glibc of the gnu builds, tests before publishing, pinned actions)
- docs: re-pin to repo-guides 5.4.0 (instructions v8): the `conduct.approve-change` pin exempts the in-repo records `conduct.record-now` requires; no new MUST, no hunk skipped
- ci: the release workflow builds nothing when the tag does not match `Cargo.toml`, `Cargo.lock` and the `CHANGELOG.md` heading (B50)
- docs: record the B50 dry run and close B50; all 12 targets built
- docs: harvest seven lessons into `docs/note/` and send them to the skills' inbox; open B50, the release workflow's missing version check

### 2026-12-23

- docs: mark B36, B48 and B49 done after the v0.11.0 and v0.11.1 releases

## [v0.11.1] - 2026-12-23

### 2026-12-23

- fix: the v0.11.0 binaries report `wedi 0.10.2` because the tag was put on the commit before the version bump; release the same code as 0.11.1 (B49)

## [v0.11.0] - 2026-12-23

### 2026-12-23

- fix: show the tag's notes on the GitHub Release page instead of the release commit's subject (B36)
- docs: add `docs/note/` with lessons on GitHub Release text from an annotated tag
- docs: mark the GitHub Release lessons as absorbed; add one on `#` headings lost from tags
- docs: the tag is overwritten only when the checkout step has no `ref:` input
- docs: code audit 2026-12-23, findings opened as B37–B48
- docs: record the B40 decision (keep owner and group, write in place as the fallback)
- fix: clear the old selection and search after a jump or reload. Typing after Go to line
  or Find replaced the old selection, possibly off screen (B37); after a Ctrl+E reload, Ctrl+P could
  jump to a row that no longer exists (B42). With selection mode on but nothing selected yet, copy, cut
  and editing keys now act as if there were no selection; copy used to empty the clipboard (B45)
- fix: keep [modified] when undo can't get back to the original text. Past 1,000 undo steps
  the rest counted as saved, and Ctrl+Q quit without a warning (B41)
- fix: read the file with the encoding given by -f, -e or Ctrl+E. It was ignored when the
  bytes were valid UTF-8 but still used on save, which ruined UTF-16 files without a byte-order mark (B39)
  - changed: Ctrl+E, `-f gbk` and `-e gbk` no longer convert a UTF-8 file, they show it as GBK; use `-t gbk`
  - a file with a byte-order mark is saved in its own encoding when only `-f` is given or after Ctrl+E,
    which says so
  - new, empty and converted UTF-16 files get a byte-order mark, so wedi can open them again
  - encodings that can't be decoded, such as `iso-2022-kr`, are refused
- fix: only LF, CRLF and CR end a line. Form feed, U+2028 and similar characters now stay inside
  the line; typing after End landed on the next line and copying added a newline (B43)
- fix: scroll wrapped text by screen row. A line taller than the screen couldn't be seen past
  its first screen, and typing there was blind (B38)
  - changed: Page Up / Page Down move one screen of rows; they used to skip the rest of a long line
  - changed: the top of the screen can be the middle of a line; the line number shows only on its first row
  - fix: after a far jump into wrapped text, the target line is on screen right away
- fix: keep the owner and group when saving. `sudo wedi` on another user's file left it owned by root (B40)
  - fix: files in a directory you can't write to, and single files mounted into a container, can be saved.
    These are written directly, so a crash or full disk during the save can leave them incomplete
  - changed: saving a file you have no write access to fails, even in your own directory; it used to
    replace the file with one you own
- ci: limit release permissions and pin the release tools. Only the job that publishes can write to the
  repo, `cross` and the release action are fixed to a commit, and official actions run on Node 24 (B48)
  - a manual run of the release workflow builds every target and publishes nothing
  - CI also runs the tests without default features, and `cargo audit`
- fix: ignore Ctrl and Alt shortcuts in prompts. They typed their letter, and Ctrl+Y answered yes when
  asked whether to discard unsaved changes. Ctrl+H now deletes and Ctrl+J / Ctrl+M confirm, for terminals
  that send those for Backspace and Enter (B44)
- fix: show text at once after a far jump in a highlighted file. Ctrl+End in 100,000 lines blocked for
  seconds; the text now appears without color first, is colored a few seconds later, and keys work meanwhile (B46)
- refactor: remove duplicate code and state the minimum Rust version, 1.87 (B47)
  - `wedi-core`: `Keymap::unbind` also turns off built-in keys; `ClipboardManager::is_available` is
    deprecated, since it always returned true

## [v0.10.2] - 2026-12-23

### 2026-12-23

- feat: list the main encodings when an encoding name is not supported, on the command line and in Ctrl+E (B35)
- docs: describe the current highlighting strategy in the README
- fix: keep the text when changing the encoding (Ctrl+E) of a file that was deleted or moved on disk.
  It was replaced by an empty buffer with no undo. A new file that was never saved now keeps its
  text too, without the "Unsaved changes will be lost" prompt (B34)
- fix: draw the cursor on the right row after commands on wrapped lines: Go to line, Cut, Paste,
  Select all, Tab/Shift+Tab and comment toggling (B33)
- refactor: use windows-sys instead of winapi. The `wedi` package itself no longer needs
  a Windows API crate
- chore: update crossterm to 0.29
- chore: update unicode-width to 0.2. Rare scripts, combining marks, newer emoji and symbols such as
  `☰` now take the columns current Unicode gives them; common CJK text is unchanged
- refactor: use std LazyLock instead of once_cell
- chore: drop the unused serde dependency
- refactor: remove the wedi library target, record where syntaxes.bin came from (B29, B31). Code that
  used `wedi::wedi_core` should depend on `wedi-core` directly
- test: cover the find, go-to-line and encoding commands; split View::render. No behavior change;
  terminal output is byte-identical before and after (B28, B24)
- refactor: split dispatch_command into one method per command. No behavior change (B23)
- test: cover the editor commands and command-line paths that had no tests (B28, first half).
  Editor tests use an in-memory clipboard and never touch the real one
- chore: update anyhow, tempfile and rustix for security advisories (B30). `cargo audit` still lists
  `bincode` as unmaintained; it only reads data embedded in the binary
- fix: leave lines over 10,000 bytes unhighlighted so they stay editable. One key on a 1.18 MB line took 3.6 s,
  now 0.17 s; a comment or string opened inside such a line does not color the lines after it (B27)
- fix: warn before saving over a file changed on disk; press Ctrl+S again to save anyway (B32)
- fix: save through a temp file nobody else can prepare or read. A symlink planted at the temp file's name
  redirected the save into another file, and a private file's content was briefly readable by others (B26)
- fix: show control characters as symbols instead of sending them to the terminal. Opening a file could change
  the terminal's title or write its clipboard, through its content or its name (B25)
- docs: fix plan for the 2026-12-19 audit (`docs/plan/2026-12-23-audit-fixes.md`) and corrections to
  the audit record: B26 is P2, B27 is 3.5 s per keystroke and comes from highlighting only, B30's
  patched versions exist, and saving over an outside change gets its own row (B32)

### 2026-12-19

- docs: code audit re-check at `579df15` (unchanged since 2026-09-24's `4a76499`). B3–B21 fixes
  all still hold (repro'd on the real binary). New findings, scheduled as BACKLOG B23–B31:
  escape sequences from file content/names reach the terminal unfiltered (B25), the save path's
  temp-file name is predictable and a planted symlink gets followed (B26), syntax highlighting
  makes a single very long line take 3.5 s per keystroke (B27), `dispatch_command` is an
  849-line/cognitive-complexity-80 match that was never split despite the prior audit flagging it
  (B23), workspace line coverage is 60.3% with `main.rs` and `dialog.rs` thin (B28), plus smaller
  cleanup (B24, B29–B31). `docs/audit/2026-12-19-code-audit.md`;
  `docs/audit/2026-12-19-code-audit/repro.sh` reruns every real-binary repro

### 2026-12-17

- docs: re-pin to repo-guides 5.2.0 (5.1.2 nest-only, 5.1.3 work-only, 5.2.0 new SHOULDs conduct.sync-on-touch/conduct.backup-ledger — none apply here): no new MUST, no template change, instructions stays v7

### 2026-12-16

- docs: re-pin to repo-guides 5.1.1 (5.1.0 new SHOULDs docs.backlog-archive/docs.changelog-window/docs.summary-line; 5.1.1 a procedure wording fix): no new MUST, instructions stays v7; no BACKLOG.md; repo cuts releases so changelog-window n/a

### 2026-12-11

- docs: re-pin to repo-guides 5.0.0 (instructions v7; 5.0.0 changes only the work profile): CONTEXT gains `VCS: git`. Skipped instructions v7 hunks: H1 (work MUST rules in the precedence line), H2/H3 (`VCS: none` readings)

### 2026-12-10

### Changed
- docs: adopt repo-guides 4.0.0, replacing the frozen repo-docs: `CONTEXT.md` gains the `Guide: repo-guides 4.0.0` line; `AGENTS.md` is rewritten as an index (instructions template v6) that pins every MUST conduct rule of core and the `dev` profile and keeps four repo rules (reference pointers; CI commands run locally and no stdout/stderr writes while the TUI is up; key-binding sync; CLI-flag sync); build, run, test, lint and release commands, code style, testing guidelines, the feature-placement pointer, common patterns, performance and CI notes move to `docs/reference/development.md`, indexed in `docs/reference/README.md`; the glossary line and the same-commit changelog line are dropped as covered by `docs.glossary` and `conduct.task-commit`; no `Overrides:` line, no new ADR; `CLAUDE.md` is the single line `@AGENTS.md` (unchanged)

### 2026-12-09

### Changed
- Docs: agent instruction file is `AGENTS.md`; `CLAUDE.md` is the single line `@AGENTS.md` (repo-guides `docs.instruction-file`, wensdev T11)

### 2026-11-20

### Changed
- Docs: BACKLOG dependency-drift row promoted from Watching to Open as B22 (its trigger fired); Done rows carry commit hashes; Watching rows re-read. AGENTS.md links to `ARCHITECTURE.md` for cache invalidation, the release profile and the feature module map (moved there) instead of restating them. The code audit's library probes are committed at `docs/audit/2026-09-24-code-audit/probe.rs`. CONTEXT tmp row: scratch is swept at each release

### 2026-11-19

### Changed
- Docs: `CONTEXT.md` declares `Profile: dev`; the code audit's and the backlog's `Status:` lines use exact values (`Resolved (2026-09-24)`; the B18 caveat stays in BACKLOG Pending verification); `docs/reference/README.md` names the `help::tests` check that keeps `KEYMAP.md` in sync

## [v0.10.1] - 2026-09-29

### Changed
- AGENTS.md: the import-order rule now matches the code (`std` sorted alphabetically with external crates, then internal modules); dropped naming, `&str`/lifetime and assertion rules that restate Rust defaults already enforced by rustc lints and `clippy -D warnings`

### 2026-09-24

### Fixed
- `cargo clippy --workspace --all-targets -- -D warnings` passes again, with and without default features (B14)
- Memory leak: every render leaked a cloned syntax theme (~9 KB per redraw); the highlighter now borrows the theme from the global theme set (B12)
- Crash: copying or cutting after Tab/Shift+Tab/comment-toggle on a selection, or after Undo/Redo, panicked and lost unsaved work; block operations now keep a whole-line selection and Undo/Redo clear it (B3)
- Save no longer damages encodings: UTF-16LE/BE files were written as UTF-8, a byte-order mark was dropped, and characters the save encoding can't hold were written as `&#NNNN;` while reporting "File saved"; such saves now fail with a message and leave the file untouched (B4)
- Search on a line with multi-byte text (e.g. CJK) put the cursor at the match's byte offset, so typing landed on the wrong column or line; the cursor now lands on the match (B8)
- Cursor drawn on the wrong row after toggling wrap mode (Ctrl+O), line numbers (Ctrl+L), resizing, or Undo/Redo; moving up into a wrapped line above the viewport landed on its first visual line instead of its last (B9)
- With syntax highlighting on, tab-indented lines were drawn with 8-column tabs while the cursor assumed 4, so the cursor sat inside the text; highlighted lines now expand tabs to 4 spaces like plain rendering (B10)
- In CRLF files, Backspace/Delete at a line break took two presses to join lines, and Enter, paste and comment toggling inserted LF; lines now join in one press and edits keep CRLF (B7)
- Opening a file with bytes invalid in its encoding replaced them with `�` silently, and saving destroyed them; the status bar now warns on open, and saving needs a second Ctrl+S (B5)
- Saving truncated and rewrote the file in place, so a crash or full disk mid-save could lose it; saves now write a temp file and rename it over the original, keeping symlinks and permissions (B6)
- Toggling a comment turned tab indentation into spaces (breaking Makefiles), and unknown file types such as JSON, HTML, CSS and Markdown got `#` comments; indentation is now kept as-is and those types show "No comment style" (B11)
- Pasting into the search, go-to-line and encoding prompts did nothing, and resizing the window while a prompt, confirmation or the help panel was open left it drawn at the old size; prompts now accept paste (first line) and dialogs redraw at the new size (B13)
- Over SSH on Linux (no Wayland/X display) copy silently failed and paste inserted nothing; failing clipboard commands are now detected and copy/paste fall back to the internal clipboard with a status message. Windows clipboard API failures are detected too, and AltGr characters (reported as Ctrl+Alt on Windows, e.g. `@ { [ ] €`) are typed instead of dropped (B18)
- Undo removed one character at a time and needed several steps for one multi-line indent or comment toggle, and undoing back to the last save still showed the file as modified; undo now goes one word or one command at a time and clears the modified flag at the save point (B15)
- The status-bar width of a line containing tabs now matches the layout: all width calculations share `utils::display_width`, which counts a tab as 4 columns (B21)
- Pressing F21 (Shift+F9 on some terminals) no longer triggers a window resize: resizes arrive as `InputEvent::Resize` instead of a fake F21 key (B21)
- A status message starting with "DEBUG" no longer turns on the debug column ruler; only `--debug` does. Each frame scrolls once instead of twice (B21)
- Ctrl+H now deletes the previous character like Backspace, because many terminals send `^H` for Backspace or Ctrl+Backspace; help is on F1 only (B21)
- Ctrl+D on a last line without a trailing newline removes the line instead of leaving an empty one behind (B21)
- Opening a file that does not exist yet no longer marks it modified, so quitting without typing needs no confirmation (B21)
- No underflow panic in debug builds when the window is narrower than about 5 columns (horizontal scroll margin, dialog cursor) (B21)
- Ctrl+F jumps to the first match at or after the cursor, wrapping to the top, instead of always the first match in the file (B21)
- The help panel now lists Enter / Ctrl+J / Ctrl+M (insert newline) and Shift+Ctrl+PgUp/Dn (select 1/10 of the file), which were bound and in `KEYMAP.md` but missing from the panel (B2)
- Pasting a multi-line text into a prompt (Search, Go to line, Change encoding) keeps only the first line again when the terminal sends the line break as `\r`, as tmux and most terminals do; the `\r` was inserted and garbled the prompt row. The help panel scrolls while an arrow key is held (B17)
- Syntax highlighting: a block comment or string opened more than 100 lines above the screen no longer shows as code in files over 500 lines, and Undo, paste, indent and comment toggling now re-colour the lines below. Highlighting resumes from saved parser checkpoints every 64 lines, so scrolling and typing no longer re-parse the file from the top (B16)
- An unknown `--theme` name exits with `Unknown theme '…'; see --list-themes` instead of silently opening without highlighting (B19)
- Pasting multi-line text from outside wedi that ends in a newline inserts it at the cursor; only a line wedi copied itself (Ctrl+C with no selection) still pastes above the current line (B19)
- Debug output no longer writes over the editor screen: `debug_log!` appends to `wedi-debug.log` in the system temp directory and only with `--debug` (debug builds no longer log by default); an unknown `-l` language now shows its warning in the status bar instead of flashing on stderr (B19)
- Rendering: each frame is written to one buffer and flushed once (it used to go through a 1 KiB line buffer with several flushes, which flickers over SSH); rows find their search matches by binary search; the status-bar path is resolved at load and save instead of every frame; layouts are borrowed, not cloned, per row; line length and UTF-8 detection no longer copy text (B19)

### Tests
- `Editor` command dispatch now runs headless (`Editor::with_terminal`, `Terminal::with_size`), with regression tests in `src/editor.rs` (B17, in progress)
- CI re-enabled (`.github/workflows/ci.yml`): fmt, clippy `-D warnings` with and without default features, and `cargo test --workspace` on Ubuntu, Windows and macOS for pushes and PRs to `main` (B1)
- Help panel, `KEYMAP.md` and `handle_key_event` are checked against each other: every documented key must be bound, both lists must name the same keys, and every bound shortcut must be documented (`src/help.rs` tests) (B2)
- Dialog key handling is unit-tested: `src/dialog.rs` splits the prompt, confirm and help-panel state out of the event loops (`LineInput`, `confirm_answer`, `HelpPanelState`), with tests for CJK editing and cursor width, bounds, paste, confirm keys and help-panel scroll limits (B17)

### Docs

- docs: code audit (`docs/audit/2026-09-24-code-audit.md`) resolved — B1–B21 closed, B18 awaits verification on Linux over SSH and a German Windows layout
- docs: reorganize into `docs/` layout (`CONTEXT.md` index, `docs/reference/` glossary, architecture, keymap, CLI; `docs/plan/BACKLOG.md`; documentation audit record)
- `CLAUDE.md` is now a pointer; its architecture overview moved to `docs/reference/ARCHITECTURE.md` with corrections (pico-args not clap, native clipboard not arboard, undo/redo stacks)
- `AGENTS.md` holds conduct only; CI notes corrected (CI is disabled)
- README: syntax-highlight toggle is Ctrl+T (was listed as Ctrl+J); added Ctrl+E, Ctrl+PageUp/Down, mouse wheel, `-e`, `-l/--language`, `--list-languages`; corrected ESC behavior and technical stack
- Fixed v0.2.0 release date
- docs: code audit record (`docs/audit/2026-09-24-code-audit.md`) — 34 findings, 18 confirmed by probes or real-binary repros; scheduled as backlog rows B3–B21

### Removed
- Stale `Cargo.toml.backup` and unused duplicate root `assets/syntaxes.bin`
- The `wedi-widget` crate: its `EditorConfig` and `ScreenLayout` moved to `wedi_core::config` and `wedi_core::screen_layout`; the `LineLayout` and other re-exports are available from `wedi_core` directly (B20)
- Dead code (about 400 lines): the inert `mouse-support` feature (mouse capture was never enabled; the wheel works because terminals send arrow keys), `EditorConfig`, `ScreenLayout`, `LineWrapper`, `Terminal::read_key` / `set_cursor_position` / `hide_cursor` / `flush`, `RopeBuffer::save_as` / `can_undo` / `can_redo`, `HighlightEngine::detect_syntax_from_content`, `View::invalidate_lines`, `Command::ClearSelection`, and blanket `#[allow(dead_code)]` attributes that hid them (B21)

## [v0.10.0] - 2026-07-18

### Added
- Search matches are now highlighted while search mode is active — all matches get a dark-yellow background, the current match a bright-yellow background (new `wedi_core::SearchHighlight` passed to `View::render`)
- About page in the help panel (Tab/←/→ switches between Help and About) showing description, version, author, license, GitHub URL, and privacy statement
- Conventional keybindings `F1` (help), `F3`/`Shift+F3` (find next/previous)

### Changed
- **BREAKING**: `Ctrl+S` now saves the file (conventional binding); selection mode is toggled with `Alt+S` only. `Ctrl+W`/`Alt+W` remain as save aliases (help, README updated)
- ESC now dismisses one layer per press (message → selection/selection mode → search mode) instead of clearing everything at once; help text updated
- `PageUp`/`PageDown` cycle through matches while search mode is active and page otherwise (same smart-jump behavior as `Ctrl+N`/`Ctrl+P`; help, README, CLAUDE.md updated)
- Syntax highlighting is now preserved on rows outside the selection; only selected rows fall back to plain reverse-video rendering
- Confirm dialog now accepts `Enter` as yes (shown as `(Y/n)`)
- Help screen title now shows the app version (e.g. `WEDI v0.10.0 HELP`)
- refactor: help content is now structured data (`get_help_sections()`); the help panel renders section headers and key columns with colors and CJK-safe alignment
- refactor: single shared encoding label table `wedi_core::buffer::parse_encoding_label()`, replacing duplicated copies in `main.rs` and `editor.rs`
- refactor: `Cut`/`CutInternal` now share one `do_cut()` helper; `JumpTenthUp/Down` and their selection variants share one `jump_tenth()` helper

### Fixed
- `Ctrl+F` now jumps to the first match instead of the second (off-by-one in the initial jump); the first `Ctrl+N` after a search reports `Match 2/N` as expected
- Buffer-modifying commands (typing, delete, cut, paste, undo/redo, comment toggle, indent) now exit search mode, so stale match highlights no longer reappear after an edit or undo
- `cargo build --no-default-features` now compiles — the root and widget crates no longer hard-enable `wedi-core` default features; `mouse-support`/`syntax-highlighting` are forwarded properly (new `wedi-widget/mouse-support` feature, on by default)
- Update cached terminal size on resize so dialogs (search, go-to-line, encoding, help) render at the correct position after the terminal is resized
- Dialog text truncation now uses visual width instead of byte slicing, preventing a panic when CJK input exceeds the screen width; dialog cursor position now accounts for CJK double-width characters
- Help text and README listed `Ctrl+J` for toggling syntax highlight; the actual binding is `Ctrl+T`
- Clear syntax highlight cache when cutting a whole line (`Ctrl+X`/`Alt+X` without selection), matching `Ctrl+D` behavior and avoiding stale highlight residue

## [0.9.0] - 2026-06-07

### Added
- **wedi-core**: `Alt+W` as a supplementary keybinding for Save, for browser-based SSH terminals (e.g. Cloudflare) where `Ctrl+W` is intercepted to close the browser tab
- **wedi-core**: `Alt+S` as a supplementary keybinding for toggling selection mode, for browser-based SSH terminals where `Ctrl+S` is caught by XOFF flow control

### Docs
- Added Wenget install instructions to README

## [0.8.7] - 2026-02-26

### Added
- Status bar now displays full file path (absolute path) aligned to the right
- Path truncation with ellipsis prefix (…) when path exceeds screen width
- Added `RopeBuffer::file_display_path()` method for returning absolute file paths

## [0.8.6] - 2026-01-23

### Added
- **wedi-core**: Added `View::new_simple(rows, cols)` method for creating View without Terminal dependency
- **wedi-core**: Added `View::resize(rows, cols)` method for runtime size adjustment
- **wedi-widget**: Re-exported `Search` type from wedi-core for convenience
- **Documentation**: Added comprehensive rustdoc comments to `EditorConfig`, `ScreenLayout`, and `View` methods
- **Documentation**: Added comprehensive project overview (CLAUDE.md) covering architecture, code flow, and development guidelines

### Changed
- **wedi-widget**: Cleaned up module structure by removing incomplete/incompatible `state.rs` and `renderer` modules
- **wedi-widget**: Updated public API exports to include `Search`, `ScreenLayout`, and `LineLayout`

### Fixed
- **wedi-widget**: Fixed compilation by aligning widget API with current wedi-core implementation

## [0.8.5] - 2026-01-18

### Fixed
- **Multi-line Paste (Termius/iOS)**: Fixed paste issue in terminals that send Ctrl+J for newlines
  - Added `Ctrl+J` (LF, ASCII 10) and `Ctrl+M` (CR, ASCII 13) handling as newline input
  - Terminals like Termius on iOS send newlines as control characters instead of key events
  - This complements the previous fix for Bracketed Paste Mode

### Changed
- **Keybinding**: Changed "Toggle Syntax Highlight" shortcut from `Ctrl+J` to `Ctrl+T`
  - `Ctrl+J` is now used for newline input (required for Termius compatibility)

## [0.8.4] - 2026-01-18

### Fixed
- **Multi-line Paste**: Fixed issue where pasting multi-line text from terminal would merge all lines into one
  - Enabled Bracketed Paste Mode for proper terminal paste detection
  - Added `InputEvent` type and `read_input()` method to distinguish keyboard events from paste events
  - Added `PasteText` command for direct text pasting with proper line break handling
  - Normalized `\r` characters to `\n` in both paste events and keyboard input

## [0.8.3] - 2026-01-15

### Fixed
- **Mouse Interaction**: Disabled mouse capture in raw mode to allow text selection and better terminal interaction

## [0.8.2] - 2026-01-15

### Fixed
- Fixed winapi dependency issue for Windows builds

## [0.8.0] - 2026-01-12

### Added
- **Workspace refactoring**: Split into `wedi-core` and `wedi-widget` crates for reusability
- **crates.io ready**: Both library crates now include proper metadata for publishing
  - `wedi-core`: Core editor primitives (buffer, cursor, keymap, syntax highlighting)
  - `wedi-widget`: TUI widget for embedding wedi editor in applications
- Added `repository`, `homepage`, `documentation`, `keywords`, `categories` to Cargo.toml

### Changed
- **Architecture**: Refactored from monolithic to workspace structure
- `Keymap` now implements `Default` trait via derive macro
- Conditional compilation for syntax-highlighting related imports

### Fixed
- Fixed `test_partial_wide_char` test - now correctly checks visual width instead of byte length
- Fixed unused import warnings in `view.rs` with proper `#[cfg]` attributes

## [0.7.0] - 2026-01-08

### Added
- **Ctrl+O shortcut**: Toggle display mode (wrap/scroll) independently from line numbers
- Separated display mode toggle from line number toggle for more flexible control

### Changed
- **Ctrl+L behavior**: Now only toggles line numbers (previously also toggled display mode)
- **Delete line in selection mode**: Now deletes all lines that contain the selection (previously only deleted selected text)

### Removed
- Removed development documentation files (moved to devs/ folder)
- Removed install scripts (install.ps1, install.sh)

## [0.6.0] - 2026-01-06

### Added
- **Syntax highlighting theme parameter**: Use `--theme <THEME>` to set theme via command line
- **Installation options**: Added support for Wenget and WinGet package managers

### Fixed
- Resolved cargo fmt and clippy warnings for cleaner codebase

## [0.5.2] - 2025-12-27

### Added
- **Single-line/Multi-line display mode toggle**: Press Ctrl+L to switch between modes
  - **Multi-line mode (default)**: Shows line numbers, long lines wrap to next visual line
  - **Single-line mode**: Hides line numbers, long lines scroll horizontally
- **Horizontal scrolling** in single-line mode with automatic cursor following
- **Full syntax highlighting support** in single-line mode using ANSI escape code slicing
- New `src/utils/ansi_slice.rs` module for proper ANSI escape sequence handling

### Fixed
- Fixed syntax highlighting display bug in wrap mode where characters were duplicated at visual line boundaries
- Syntax highlighting now correctly renders across all visual lines (previously only worked on first visual line)

### Technical
- Added `offset_col` and `wrap_mode` fields to View struct
- Added `slice_ansi_text()` function for slicing text with ANSI codes by visual width
- Modified `LineLayout::new()` to support wrap parameter
- Updated cursor movement (`move_up`/`move_down`) to handle single-line mode correctly

## [0.5.0] - 2025-12-24

### Added
- **In-editor help dialog**: Press Ctrl+H to display keyboard shortcuts and usage guide
  - Scrollable full-screen help dialog with all keyboard shortcuts
  - Supports navigation with arrow keys, Page Up/Down, Home/End
  - Press ESC to close and return to editing
- Centralized help content system - both `--help` and Ctrl+H use the same source

### Changed
- Ctrl+H now opens help dialog (previously used as alternative for Home key)
- Refactored help message system for consistency between CLI and in-editor help

## [0.4.0] - 2025-12-24

### Added
- Smart search mode with state management (Ctrl+F to enter, ESC to exit)
- Search query persistence - previous search term is automatically filled in next search
- Cursor movement support in search dialog (Left/Right arrows, Home/End, Delete)
- Smart navigation shortcuts:
  - Ctrl+N/P: Jump to next/previous search result when in search mode, otherwise PageDown/PageUp
  - PageUp/Down: Jump to search results when in search mode, otherwise normal paging

### Changed
- **BREAKING**: Changed syntax highlighting toggle from Ctrl+H to Ctrl+J
- **BREAKING**: Removed F3/F4 keybindings (replaced by smart PageUp/Down and Ctrl+N/P)
- Search mode now has explicit state - ESC exits search mode while preserving search results
- Improved search dialog with full cursor editing capabilities

### Fixed
- Search mode now properly toggles between search navigation and normal paging
- Search results are preserved until a new search is initiated

## [0.3.0] - 2025-12-04

### Changed
- **BREAKING**: Simplified syntax highlighting modes from three modes (Disabled/Fast/Accurate) to simple on/off toggle
- Ctrl+H now toggles syntax highlighting between Enabled/Disabled instead of cycling through modes
- Improved syntax highlighting performance with incremental processing strategy
  - Small files (≤500 lines): Process from start for accuracy
  - Large files: Process visible area ± 100 line buffer for performance
- Optimized highlighting cache strategy for better memory usage

### Fixed
- **Critical**: Fixed syntax highlighting artifacts on Linux terminals caused by newline characters in highlighted output
- Fixed cursor position misalignment when editing with syntax highlighting enabled
- Fixed phantom characters appearing after deletion operations in highlight mode
- Fixed visual line duplication when inserting newlines with syntax highlighting

### Removed
- Removed "Fast" syntax highlighting mode (merged functionality into single accurate mode)
- Removed complexity of multi-mode switching for better user experience

## [0.2.3] - 2025-12-02

### Added
- Extended file type detection for shell configuration files (.bashrc, .zshrc, .profile, etc.)
- Support for Bash/Shell Script syntax highlighting on shell config files

### Changed
- Improved special filename handling with more robust syntax detection fallbacks
- Enhanced compatibility with various shell configuration file naming conventions

## [0.2.2] - 2025-12-02

### Changed
- Removed .claude directory from git tracking
- Updated .gitignore for better local development file handling

### Fixed
- Fixed selection mode behavior: now clears selection after copy/cut operations instead of just disabling selection mode

## [0.2.1] - 2025-12-01

### Added
- `--theme <THEME>` command-line option to set syntax highlighting theme
- `--list-themes` command-line option to list all available themes (7 themes)
- Support for custom theme selection on startup

### Changed
- Updated help documentation to include new theme options

### Fixed
- Improved theme selection and display clarity

## [0.2.0] - 2025-11-27

### Added
- Syntax highlighting support for 219+ programming languages
- Three syntax highlighting modes: Disabled, Fast, Accurate
- Ctrl+H shortcut to toggle syntax highlighting modes
- Support for both 24-bit true color and 256-color terminals
- Syntax definitions from bat project (MIT/Apache 2.0 licensed)

### Changed
- Enhanced rendering performance with syntax highlighting cache

## [0.1.0] - Initial Release

### Added
- Basic text editing functionality
- Multi-platform support (Windows, macOS, Linux)
- Clipboard operations (Ctrl+C, Ctrl+X, Ctrl+V)
- Undo/Redo support (Ctrl+Z, Ctrl+Y)
- Search functionality (Ctrl+F, F3, F4)
- Line comment toggling (Ctrl+/)
- Multiple character encoding support (UTF-8, GBK, Big5, Shift-JIS, etc.)
- Line numbers display toggle (Ctrl+L)
- Go to line (Ctrl+G)
- Selection modes with Shift or Ctrl+S
- Auto-save on quit with confirmation
