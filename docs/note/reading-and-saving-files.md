# Reading and saving a user's files

What a program has to keep when it reads a file in one encoding and writes it back. Learned from wedi's
two audits of December 2026.

## Lessons

### 1. A save by temp file and rename makes a new file

Making saves atomic fixed truncation, then brought two faults of its own. The temp file had a
predictable name and was opened with plain create, so a symlink planted there redirected the save, and
a private file's content was briefly readable by others (B26, `bf67fa0`). The renamed file belonged to
whoever saved, so `sudo wedi` turned `bob:team` into `root:root`, and a file in a read-only directory
could not be saved (B40, `e8b5574`).

Create the temp file exclusively, under a random name, owner-only until the target's mode is copied,
and remove only a file this save created. Restore owner and group; when that, the temp file or the
rename is refused, write into the file instead, which is not crash-safe. A file the user may not write
is refused, not replaced.

The ownership loss was reproduced in a Linux container. Extended attributes and ACLs are still lost on
the rename path. Symlinked targets and outside changes are covered by
`~/repos/confy/docs/note/editing-user-files.md` lesson 4.

- Sent (2026-12-25) → wens-dev-principles: new `cli` rule on what an atomic save must create and keep

### 2. A named encoding beats detection, and a tool can reopen what it writes

`-f`, `-e` and the reload key were ignored when the bytes were valid UTF-8, but still set the save
encoding. UTF-16 without a byte-order mark and with ASCII text is valid UTF-8, so it was shown with NULs
and saved doubled: 24 bytes became 48. wedi made such files itself. Read by byte-order mark first, then
the encoding given, then detection; save with the encoding actually read; write the mark on new and
converted UTF-16 files (B39, `095dad1`).

- Sent (2026-12-25) → wens-dev-principles: new `cli` rule that an explicit input option overrides detection, and that output must be readable by the same tool

## Cases

- [2026-12-19 code audit](../audit/2026-12-19-code-audit.md): N2 (lesson 1)
- [2026-12-23 code audit](../audit/2026-12-23-code-audit.md): B39, B40
- [Backlog, Done](../plan/BACKLOG.md): B26, B39, B40
