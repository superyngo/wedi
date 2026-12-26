# Backlog
Status: In progress

The one living record of open work. Rows move to Done with the commit that closed them and are
never deleted. Evidence is file + symbol, never a line number. `Verified` is the date the row was
last checked against the tree — not when it was opened.

## Open

From the [2026-12-23 code audit](../audit/2026-12-23-code-audit.md); `probe.py` is in its folder.

| ID | Opened | Verified | Pri | Finding | Evidence | Effort | Acceptance |
|---|---|---|---|---|---|---|---|
| B51 | 2026-12-25 | 2026-12-25 | P3 | Release workflow, behind `create-release-workflow` 1.4.0: the gnu builds run on `ubuntu-latest` and ask for glibc 2.39, so they do not start on Debian 12 or Ubuntu 22.04; the musl files do not have this limit; no test job before publishing; most actions are pinned by tag only | `.github/workflows/release.yml`; the published v0.11.1 x86_64 gnu binary asks for `GLIBC_2.39` (`readelf --version-info`), which Debian 12 (2.36) and Ubuntu 22.04 (2.35) lack; start failure seen with another tool built the same way | S | gnu legs name their image and check their glibc; the release text names the musl file first; publishing needs a test job; actions pinned to commits |

## Pending verification

Landed, but the check needs a platform or pipeline not available locally.

| Item | Closed by | Verifies when | Fallback |
|---|---|---|---|
| B18 clipboard fallback and AltGr (audit F19, F20). `pipe_to`/`read_from` treat a non-zero exit as failure; Windows checks `OpenClipboard`/`SetClipboardData`; Editor falls back to the internal clipboard with a message; `CONTROL\|ALT` + non-letter char inserts. Verified on macOS (normal and with no clipboard tools on `PATH`) | `c6493cc` `fix: fall back to the internal clipboard when the system one fails` (2026-09-24) | Copy/paste over SSH on Linux falls back internally; AltGr+Q types `@` on a German Windows layout | Unit tests in `clipboard.rs` and `bindings.rs` (Linux runs them in CI) |

## Awaiting external

Blocked on a person or third party. **Not counted as open**.

| Item | Blocked on | Ready when |
|---|---|---|
| WinGet publishing | winget-pkgs package removal / repo rename | `.github/workflows/winget.yml.disabled` can be re-enabled |

## Watching

Known, deliberately not scheduled.

| Item | Why not now | Trigger | Re-read |
|---|---|---|---|
| More syntax themes | 7 syntect built-ins cover light and dark | User request | 2026-11-20 |
| Large-file performance beyond highlighting (highlighting is B16) | No measured regression outside highlighting | A reported slowdown with a reproducible file | 2026-11-20 |
| Many lines just under the 10,000-byte highlighting limit: 0.35 s per key with 50 of them (`repro.sh r5`, `many.js`), 0.08 s without highlighting | Rare files; the owner chose the limit | A report, or lowering `MAX_HIGHLIGHT_LINE_BYTES` for another reason | 2026-12-23 |
| LSP support, multi-cursor, split view, plugins | Long-term ideas; conflict with the minimalist scope | A spec in `docs/spec/` | 2026-11-20 |
| CHANGELOG has no entries for tagged v0.1.5–v0.1.18, v0.5.1, v0.8.1 | Content can't be reconstructed without re-reading each diff | Someone needs those releases' notes | 2026-11-20 |

## Done

| ID | Finding | Closed by |
|---|---|---|
| B50 | The release workflow did not check that the tag matches the version (B49) | 2026-12-25: `verify-versions` job (`85fb995`); script checked locally on v0.11.0 (fails) and v0.11.1 (passes); dry run 51783327250 built all 12 targets with the check skipped and published nothing. First tag run is the next release |
| B49 | The v0.11.0 binaries report `wedi 0.10.2` (tag put on the commit before the version bump) | v0.11.1 (2026-12-23): same code released from the version-bump commit; its macOS and Linux aarch64 files report 0.11.1, and the v0.11.0 page points to it |
| B48 | Release workflow gave every job write access and used unpinned release tools | v0.11.0 (2026-12-23): tag push published 12 files and `SHA256SUMS`, checksums OK |
| B36 | GitHub Release page showed the release commit's subject instead of the tag's notes | v0.11.0 (2026-12-23): the release page showed the tag's notes without a manual edit |
| B43 | FF, VT, NEL, U+2028 and U+2029 split lines, so End + typing landed on the next line and copying added a newline. `ropey` is built without `unicode_lines`; `cr_lines` stays on so old-Mac files keep their lines. `probe.py formfeed`: typing and copying keep the FF inside its line | `fix: only LF, CRLF and CR end a line` (2026-12-23) |
| B38 | Wrap mode scrolled by whole lines, so a line taller than the screen was never shown past its first screen, and the cursor was drawn over unrelated text. `View::offset_visual` counts the visual lines of the top line hidden above the screen; scrolling, drawing, cursor placement and PageUp/PageDown now work in visual lines. Go to line and Find into wrapped text also show the target at once. Owner's choice: applies to all wrapped files, not only very tall lines. `probe.py tall_line`: typed text is on screen | `fix: scroll wrapped text by screen row` (2026-12-23) |
| B40 | The renamed temp file became the user's own, so `sudo wedi` turned `bob:team` into `root:root` (reproduced in a Linux container), and a read-only directory, a sticky directory or a single-file mount couldn't be saved to. `write_atomic` now restores owner and group; when that, the temp file or the rename is refused, `write_in_place` writes into the file. Owner's choice: those saves are not crash-safe. Extended attributes and ACLs are still lost on the rename path. `probe.py metadata`: group 12 stays, the file in the read-only directory saves | `fix: keep the owner and group when saving` (2026-12-23) |
| B44 | Ctrl and Alt shortcuts typed letters in prompts; Ctrl+H did too, so Backspace failed in terminals that send `^H`, and Ctrl+Y answered yes to "Unsaved changes will be lost". `is_text_input` and `normalize_key` in `src/dialog.rs` filter keys as the editor does. `probe.py prompt_ctrl`: nothing is typed. Ctrl+V does not paste in prompts (owner's decision; the terminal's own paste works) | `fix: ignore Ctrl and Alt shortcuts in prompts` (2026-12-23) |
| B46 | Jumping deep into a large highlighted file blocked until every line above was parsed. `HighlightCache::highlight_rows_within` stops after a time budget (`HIGHLIGHT_BUDGET`, 30 ms per frame) and keeps its progress; `Editor::run` draws plain text, parses on while no input waits, then redraws in color. 100,000 lines of Rust: text after Ctrl+End in 0.03 s (was 7.4 s in the same test), color about 4 s later, keys answered within 0.06 s meanwhile. A step parses at least 64 lines, so very long lines still slow it down: 3,000 lines of 9.9 KB, 0.5 s to jump (was 28.6 s) and about 1 s per key while coloring | `fix: show text at once after a far jump in a highlighted file` (2026-12-23) |
| B47 | Stale text and duplicate code. Removed the "later stage" header comments; `Editor::delete_current_line` serves cut and delete line, and `toggle_line_comment` calls `is_commented`, `add_comment` and `remove_comment` (tests written before the change pass unchanged). `Keymap::unbind` now turns off built-in keys. `ClipboardManager::is_available` is deprecated, not removed, because `wedi-core` is published. `rust-version` is 1.87, found with clippy's `incompatible_msrv`, which CI now runs on all three systems. `CLI.md`'s temp file name was fixed with B40 | `refactor: remove duplicate code and state the minimum Rust version` (2026-12-23) |
