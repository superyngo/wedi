# Command line

Parsed by `Args::parse` in `src/main.rs` (pico-args). Key bindings are in [KEYMAP.md](KEYMAP.md).

```
wedi [OPTIONS] [FILE]
```

`FILE` defaults to `Untitled` when omitted. Unknown arguments print a warning and are ignored.

| Flag | Effect |
|---|---|
| `-h`, `--help` | Print help and key bindings, exit |
| `-v`, `--version` | Print version, exit |
| `--debug` | Debug mode: status-bar debug info and a log in `wedi-debug.log` under the system temp directory (never on screen) |
| `-e`, `--encoding <ENC>` | Read and save encoding |
| `-f`, `--from-encoding <ENC>` | Read encoding (overrides `-e`) |
| `-t`, `--to-encoding <ENC>` | Save encoding (overrides `-e`) |
| `--theme <NAME>` | Syntax **Theme**; an unknown name exits with an error ¹ |
| `-l`, `--language <NAME>` | Force the syntax, e.g. `-l rust script` ¹ |
| `--list-themes` | List themes, exit ¹ |
| `--list-languages` | List syntaxes, exit ¹ |

¹ Only with the `syntax-highlighting` feature (default).

## Encodings

Read encoding: byte-order mark > `--from-encoding` > `--encoding` > UTF-8 if the bytes are valid UTF-8 >
the system encoding. Save encoding: `--to-encoding` > `--encoding` > the encoding the file was read with.
Ctrl+E reopens the file with the given encoding and saves with the encoding it was read with. To convert
a file, use `-t`: `wedi file.txt -t gbk`. `-f gbk`, `-e gbk` or Ctrl+E on a UTF-8 file shows wrong text.
A UTF-8 or UTF-16 byte-order mark is kept on save while the save encoding is unchanged. New or empty files
saved as UTF-16, and files converted to it, get one; a UTF-16 file without one stays without. A character the
save encoding can't represent makes the save fail with `Save failed: '<char>' (U+XXXX) can't be saved as <ENC>`;
the file on disk is left untouched.
If the file has bytes that are invalid in the read encoding, they show as `�` and the status bar warns on open;
the first Ctrl+S only repeats the warning, and a second Ctrl+S in a row saves (the invalid bytes are lost).
Use Ctrl+E or `-f` to reopen the file in the right encoding instead.
Saving writes a temporary `.<name>.wedi-<random>.tmp` next to the file and renames it over the original, so a
crash or full disk never leaves a half-written file. Symlinks are followed and kept; file permissions and, on
Unix, owner and group are kept; read-only files are refused. Extended attributes and ACLs are lost, and other
hard links to the file keep the old contents.

When the original can't be replaced that way, wedi writes into the file itself: the directory isn't writable,
the owner or group can't be kept (another user's file), or the system refuses the rename (a single file
mounted into a container). A crash or full disk during such a save can leave the file incomplete. If you have
no write access to the file, the save fails.

Labels (`wedi_core::buffer::parse_encoding_label`, shared with Ctrl+E), case-insensitive:

| Label | Encoding |
|---|---|
| `utf-8`, `utf8` | UTF-8 |
| `utf-16le`, `utf16le` / `utf-16be`, `utf16be` | UTF-16 |
| `gbk`, `cp936` | GBK |
| `shift-jis`, `shift_jis`, `sjis` | Shift-JIS |
| `big5`, `cp950` | Big5 |
| `cp1252`, `windows-1252` | Windows-1252 |
| anything else | Any WHATWG label accepted by `encoding_rs::Encoding::for_label_no_replacement` |

An unknown label is refused with `Unsupported encoding: <label>` and a list of the main encodings.

## Themes

`--list-themes` prints the set; the default is `base16-eighties.dark`. Built-ins: InspiredGitHub,
Solarized (dark), Solarized (light), base16-eighties.dark, base16-mocha.dark, base16-ocean.dark,
base16-ocean.light.
