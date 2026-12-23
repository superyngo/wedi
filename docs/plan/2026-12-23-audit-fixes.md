# Fix plan for the 2026-12-19 audit (B22–B32)
Status: Done — all steps landed 2026-12-23. New bugs found on the way (B33, B34) were fixed afterwards; see BACKLOG

Covers every open row in [BACKLOG.md](BACKLOG.md). Findings:
[`../audit/2026-12-19-code-audit.md`](../audit/2026-12-19-code-audit.md). Each step is one commit
with its tests, CHANGELOG entry, and BACKLOG row moved to Done.

## Order

| Step | Row | What | Effort | Depends on |
|---|---|---|---|---|
| 0 | — | Correct the audit record, BACKLOG and `repro.sh` | S | — |
| 1 | B25 | Neutralize control characters before they reach the terminal | S | 0 |
| 2 | B26 | Create the save temp file exclusively and privately | S | 0 |
| 2b | B32 | Warn before saving over a file changed on disk | S | 2 |
| 3 | B27 | Skip highlighting on very long lines | S | 1 (same function) |
| 4 | B30 | Update `anyhow`, `tempfile`, `rustix` in `Cargo.lock` | S | — |
| 5 | B28a | Tests for the `dispatch_command` arms that open no dialog, and for `main.rs` | M | — |
| 6 | B23 | Split `dispatch_command`, no behavior change | M | 5 |
| 7 | B28b, B24 | Tests for the dialog arms through the split; clippy leads | M | 6 |
| 8 | B29, B31 | Remove `src/lib.rs`; record where `syntaxes.bin` came from | S | — |
| 9 | B22 | Dependency upgrades, one commit per crate | M | 5 |

Steps 1–4 (with 2b) are a natural patch release. Steps 5–9 change no intended behavior.

## Step 0 — correct the record

Errors found while planning:

- **B26 severity is overstated.** Planting the symlink needs write access to the document's own
  directory, not just an account on the machine. P1 → P2.
- **B27's cause was assumed.** Profiling and measurement (below) replace it. 3.9 s was the first
  frame; a keystroke is 3.5 s.
- **B30 says to wait for a patched `anyhow`.** It exists: patched from 1.0.103, 1.0.105 resolves
  today. `rustix` is patched from 1.1.6, 1.1.7 resolves today. `bincode` is also a direct
  dependency of `wedi-core`, so a new `syntect` alone does not remove it.
- **Saving over an external change (repro R3c) has no row.** Add B32, see Decisions.
- **"Every fix B3–B21 re-verified" is too strong.** The stderr part of B19 was not re-run.
  `repro.sh` also does not contain all the fix-verification commands, as the Method section claims.
- The Summary list is misnumbered, its priority table does not match the sections, and `repro.sh`
  has the old date and wrong finding numbers in its comments.

Check: the record, BACKLOG and `repro.sh` agree on numbers and priorities.

## Step 1 — B25, escape sequences reach the terminal

- **Cause:** text goes from the rope to `style::Print` unchanged. There are four entry points:
  `expand_tabs_and_build_map` (plain, selection and search rendering), `expand_tabs` in
  `highlight/engine.rs` (highlighted rendering), `View::render_status_bar` (path and message), and
  `truncate_to_width` in `src/dialog.rs` (prompts).
- **Fix:** one `display_char(char) -> char` beside `display_width` in `utils/mod.rs`, applied at
  those four points. C0 and DEL become their visible symbols (`ESC` → `␛`), C1 becomes `U+FFFD`,
  tab keeps its expansion. In the highlighter it runs on token text, before color codes are added.
- **Why it is safe:** `display_width` already counts a control character as one column and the
  replacements are one column wide, so layout and cursor math do not change. Only display changes;
  the buffer, save and copy keep the original bytes.
- **Tests:** `display_char` over all C0, DEL and C1; a highlighted line and a layout containing OSC
  sequences have no raw `ESC` except the highlighter's own colors; save round-trips the bytes.
- **Real check:** `repro.sh r1` and `r2`, both builds: pane title unchanged, no tmux buffer written.

## Step 2 — B26, save follows a planted symlink

- **Cause:** `write_atomic` opens a predictable name with `File::create`, which follows symlinks
  and reuses existing files.
- **Fix:** open with `create_new(true)`, which refuses any existing path including a symlink, and
  add a varying suffix with a bounded retry on `AlreadyExists`. The exclusive open is the actual
  protection; an unpredictable name alone is not. No new dependency.
- **Two defects in the same lines, fixed together:**
  - Error cleanup removes the temp path even if this process did not create it. Clean up only after
    a successful create.
  - Permissions are copied after the content is written, so a `0600` file's content is briefly in a
    temp file with default permissions. Create it `0600` on Unix, then copy the target's mode.
- **Tests:** a pre-existing file or symlink at a candidate name is neither written nor removed;
  mode `0600` survives a save; the existing B6 tests still pass.
- **Real check:** `repro.sh r3`: `victim.txt` unchanged, `doc.txt` a regular file with the edit.
  The repro plants the old name, so the unit test is what covers a collision with the new one.

## Step 2b — B32, save overwrites outside changes

- **Cause:** `save` never compares the file on disk with the one that was read.
- **Fix:** `RopeBuffer` records size and modification time on load, reload and save. If they differ
  at Ctrl+S, or the file is gone or newly created, warn and require a second consecutive Ctrl+S.
- **Tests:** warned once then saved; no warning on repeated saves; another command in between
  re-arms the warning; a file created by someone else after opening a new path also warns.
- **Real check:** `repro.sh r3` (R3c): the outside change survives the first Ctrl+S.

## Step 3 — B27, long lines are slow to edit

Release build, time from key to screen update:

| Line length | JS | JSON | CSS | JS, highlighting off |
|---|---|---|---|---|
| 16 KB | 0.05 s | 0.05 s | 0.07 s | 0.01 s |
| 43 KB | 0.11 s | 0.08 s | 0.09 s | 0.01 s |
| 88 KB | 0.19 s | 0.10 s | 0.14 s | 0.03 s |
| 578 KB | 1.28 s | 0.44 s | 0.58 s | 0.07 s |
| 1.18 MB | 3.53 s | 0.83 s | 1.11 s | 0.11 s |

- **Cause:** any edit re-parses the whole line in `syntect`. For JS, over half of the active time is
  memory copying called from `syntect`, and cost grows faster than length. Layout is not the
  problem: the build without highlighting stays near 0.1 s.
- **Fix:** `LineHighlighter::highlight_line` returns plain text, tabs expanded and controls
  neutralized, for a line over 10,000 bytes and leaves the parser state as it was before that line.
- **Trade-off:** such lines have no color, and a comment or string opened inside one does not
  carry over to the next line. Windowed highlighting would avoid this but needs parser state saved
  inside a line; not worth it here.
- **Tests:** a line over the limit has no color codes; the lines after it are still highlighted; a
  line at the limit is unchanged.
- **Real check:** `repro.sh r5` under 0.25 s per key. Add a fixture with 50 lines just under the
  limit, because many medium lines can add up; lower the limit if it misses the same target.
- **Result (2026-12-23):** 1.18 MB line 0.17 s per key (was 3.63 s). The 50-line fixture takes
  0.35 s and misses the target; the limit stays at the owner's 10,000. See BACKLOG Watching.

## Step 4 — B30, advisories

`cargo update -p anyhow -p tempfile -p rustix`, lock file only. Check: `cargo audit` lists only
`bincode`. Keep that one in the row as accepted: it only decodes data embedded in our own binary.

## Steps 5–7 — B28, B23, B24

- **5:** unit tests for clipboard, cursor motion, `SelectAll`, `Resize` and
  `ToggleSyntaxHighlight`, using the existing `editor_with` helper; `assert_cmd` tests for
  `--version`, `--list-themes`, `--list-languages` and bad arguments. Clipboard tests must not
  touch the user's real clipboard.
- **6:** move each arm group into its own method (`file`, `edit`, `motion`, `search`, `view`). In
  arms that prompt, separate asking from applying. Step 5's tests must pass unmodified.
- **7:** test the "applying" halves of `Find`, `GoToLine` and `ChangeEncoding`. B28's acceptance
  changes to match: the dialog loops themselves stay covered by real-binary checks. Handle the B24
  clippy leads one by one, fixed or declined with a reason.

## Step 8 — B29, B31

- **B29:** crates.io lists no reverse dependencies for `wedi`. Remove `src/lib.rs`; note it in the
  CHANGELOG, since it is technically public API.
- **B31:** the file was added on 2026-01-12 (`982fdc1`; result: really 2025-11-27, `21a09aa`, and
  it matches bat `v0.26.0`). Compare its hash with bat releases before
  that date. If none matches, record "origin version unknown" rather than guess.

## Step 9 — B22

One commit each: drop `serde`; `once_cell` → `LazyLock`; `unicode-width` 0.2; `crossterm` 0.29;
`winapi` → `windows-sys`. `ropey` 2 is a beta and stays out. `unicode-width` can change widths, so
re-run the CJK and control-character checks. The `winapi` step can only be verified by Windows CI.

## Checks for every step

`cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings` with and
without `--no-default-features`; `cargo test --workspace`; the step's real check. For steps 1–3,
run the repro before the fix to confirm it fails, then after.

## Decisions (answered 2026-12-23: B32 yes, limit 10,000 bytes, steps 0–4 approved)

1. **B32, file changed on disk since opening.** Recommended: warn and require a second Ctrl+S, the
   pattern already used for lossy files. Alternative: leave last-writer-wins and list it under
   Watching. If accepted, it goes after step 2.
2. **Highlight limit.** Recommended: 10,000 bytes. A higher limit keeps color on more lines and
   makes each key slower.
3. **Scope.** Recommended: approve steps 0–4 now and decide on 5–9 after the patch release.
