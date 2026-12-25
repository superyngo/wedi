# Editing text in a terminal UI

What an editor or any terminal program that shows and takes text has to guard against. Learned from
wedi's two audits of December 2026. Each was checked on macOS; Windows and Linux terminals were not tried.

## Lessons

### 1. Text from outside never reaches the terminal raw

File content, file names, messages and prompt text were printed as they were. Opening a file could set
the terminal's title or write its clipboard (OSC 2, OSC 52), from the content or from the name alone.
Map C0, DEL and C1 to visible symbols of the same width at every point that prints, and leave the
stored bytes unchanged (BACKLOG B25, `c1f3a96`).

`ratatui` 0.30 drops control characters from text drawn through its buffer (read in
`ratatui-core` 0.1.2, not run), so this is mainly for programs that print directly.

- Sent (2026-12-25) → wens-dev-principles: new rule that untrusted text is made visible before it is printed to a terminal

### 2. A Ctrl or Alt chord is neither typed text nor an answer

The prompt and confirm loops ignored modifiers. Ctrl+V, Ctrl+A and Ctrl+C typed `vac` into Search,
Ctrl+H typed `h` instead of deleting, and Ctrl+Y answered yes to "Unsaved changes will be lost".
Keep AltGr, which Windows reports as Ctrl+Alt (BACKLOG B44, `0073a4e`).

- Sent (2026-12-25) → tui-components: the modal dialog and the baseline keymap say that `y` / `n` and text input ignore Ctrl and Alt chords

### 3. A position dies with the cursor jump or the content it pointed into

A selection survived Go to line and Find, so the next key replaced text that was off screen. A reload
kept old search matches and put the cursor on a row that no longer existed. Several commands left the
cached wrapped row stale, so the cursor was drawn on the wrong row. A jump made by a command counts as
a cursor move, and a reload drops or recomputes everything that holds a position (BACKLOG B37, B42,
B33; `c4f5b29`, `a041263`).

- Sent (2026-12-25) → wens-dev-principles: extend the text editing contract's "bare move collapses" to jumps by command and to reloads

### 4. A view can scroll inside an item taller than itself

Wrap mode scrolled by whole lines. A line longer than the screen could not be seen past its first
screen, and text typed there was invisible. Scroll position needs an offset inside the top item, used
alike by scrolling, drawing, cursor placement and paging (BACKLOG B38, `db69e93`).

- Sent (2026-12-25) → wens-dev-principles: the scrollable list viewport covers an item taller than the viewport

## Cases

- [2026-12-19 code audit](../audit/2026-12-19-code-audit.md): N1 (lesson 1)
- [2026-12-23 code audit](../audit/2026-12-23-code-audit.md): B37, B38, B42, B44
- [Backlog, Done](../plan/BACKLOG.md): B25, B33, B37, B38, B42, B44
