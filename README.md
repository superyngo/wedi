# wedi

A lightweight, easy-to-use console text editor written in Rust.

## Features

- ✅ Cross-platform support (Windows, macOS, Linux)
- ✅ Lightweight and fast startup
- ✅ Basic text editing operations
- ✅ Line numbers display (toggleable)
- ✅ Clipboard support (copy, cut, paste)
- ✅ Selection mode with Shift key
- ✅ **Alt+S Selection Mode** (for terminals without Shift key support)
- ✅ Smart line operations
- ✅ **Undo/Redo (Ctrl+Z/Y)**
- ✅ **Search functionality (Ctrl+F)**
- ✅ **Comment toggling (Ctrl+/, Ctrl+\\, Ctrl+K)**
- ✅ **Go to line (Ctrl+G)**
- ✅ **Tab/Shift+Tab indentation**
- ✅ **Fast navigation (Ctrl+Arrows/Home/End)**
- ✅ **In-editor help (F1)**
- ✅ **Chinese character support**
- ✅ **Syntax highlighting (219+ languages)**
- ✅ **Smart incremental syntax highlighting with cache optimization**
- ✅ **Customizable syntax themes (7 built-in themes)**
- ✅ **Single-line/Multi-line display mode toggle (Ctrl+L/Ctrl+O)**

## Installation

### Using Wenget

You can install wedi using [Wenget](https://github.com/superyngo/wenget).

```bash
wenget install wedi
```

### Quick Install (One-Line Command)

#### Windows (PowerShell)

```powershell
$env:APP_NAME="wedi"; $env:REPO="superyngo/wedi"; $env:UNINSTALL="false"; irm https://gist.githubusercontent.com/superyngo/a6b786af38b8b4c2ce15a70ae5387bd7/raw/gpinstaller.ps1 | iex
```

**Uninstall:**
```powershell
$env:APP_NAME="wedi"; $env:REPO="superyngo/wedi"; $env:UNINSTALL="true"; irm https://gist.githubusercontent.com/superyngo/a6b786af38b8b4c2ce15a70ae5387bd7/raw/gpinstaller.ps1 | iex
```

#### Linux / macOS (Bash)

```bash
curl -fsSL https://gist.githubusercontent.com/superyngo/a6b786af38b8b4c2ce15a70ae5387bd7/raw/gpinstaller.sh | APP_NAME="wedi" REPO="superyngo/wedi" bash
```

**Uninstall:**
```bash
curl -fsSL https://gist.githubusercontent.com/superyngo/a6b786af38b8b4c2ce15a70ae5387bd7/raw/gpinstaller.sh | APP_NAME="wedi" REPO="superyngo/wedi" bash -s uninstall
```

The installation script will:
- Automatically detect your OS and architecture
- Download the latest precompiled binary from GitHub Releases
- Install to:
  - Windows: `%LOCALAPPDATA%\Programs\wedi`
  - Linux/macOS: `~/.local/bin`
- Add the installation directory to your PATH (if needed)

**Supported Platforms:**
- Windows (x86_64, ARM64)
- Linux (x86_64, aarch64)
- macOS (x86_64, Apple Silicon)

### Manual Installation

#### From Precompiled Binaries

Download the latest release for your platform from the [Releases](https://github.com/superyngo/wedi/releases) page.

**Windows:**
```powershell
# Extract the downloaded zip file and move wedi.exe to a directory in your PATH
# For example:
move wedi.exe %LOCALAPPDATA%\Programs\wedi\
```

**Linux/macOS:**
```bash
# Extract the downloaded tar.gz file and move wedi to a directory in your PATH
tar -xzf wedi-*.tar.gz
chmod +x wedi
mv wedi ~/.local/bin/
```

#### From Source

If you prefer to build from source, ensure you have [Rust](https://rustup.rs/) 1.87 or later installed:

```bash
# Clone the repository
git clone https://github.com/superyngo/wedi.git
cd wedi

# Build release binary
cargo build --release

# The binary will be available at:
# - Windows: target\release\wedi.exe
# - Linux/macOS: target/release/wedi

# Install manually
# Windows:
copy target\release\wedi.exe %LOCALAPPDATA%\Programs\wedi\

# Linux/macOS:
cp target/release/wedi ~/.local/bin/
chmod +x ~/.local/bin/wedi
```

## Usage

```bash
# Open or create a file
wedi <filename>

# Show help
wedi -h
# or
wedi --help

# Show version
wedi -v
# or
wedi --version

# Enable debug mode
wedi --debug <filename>

# Force a syntax / list syntaxes
wedi -l rust <filename>
wedi --list-languages
```

The full flag reference is [docs/reference/CLI.md](docs/reference/CLI.md).

### Encoding Options

wedi supports specifying different encodings for reading and saving files:

```bash
# Specify source encoding (reading)
wedi <filename> --from-encoding <encoding>
# or use shorthand
wedi <filename> -f <encoding>

# Specify target encoding (saving)
wedi <filename> --to-encoding <encoding>
# or use shorthand
wedi <filename> -t <encoding>

# Specify both source and target encoding
wedi <filename> -f <encoding> -t <encoding>

# One encoding for both reading and saving
wedi <filename> -e <encoding>
```

**Supported Encodings:**
- `utf-8` / `utf8` (default)
- `utf-16le` / `utf-16be`
- `gbk` (Chinese GBK)
- `shift-jis` (Japanese Shift-JIS)
- `big5` (Traditional Chinese Big5)
- `cp1252` (Western European Windows-1252)
- And many more...

**Encoding Priority for Saving:**
When saving files, the encoding priority is: `--to-encoding` > `--encoding` > the encoding the file was read with. Press **Ctrl+E** in the editor to reopen the file with another encoding. To convert a file, use `-t`.

**Examples:**
```bash
# Read UTF-8, save as GBK
wedi file.txt -f utf-8 -t gbk

# Convert: read with auto-detection, save as UTF-16LE
wedi file.txt -t utf-16le

# Read GBK, save as GBK
wedi file.txt -f gbk
```

### Theme Options

wedi supports customizable syntax highlighting themes. You can choose from 7 built-in themes:

```bash
# List all available themes
wedi --list-themes

# Use a specific theme
wedi --theme <THEME_NAME> <filename>
```

**Available Themes:**
1. InspiredGitHub (light theme)
2. Solarized (dark)
3. Solarized (light)
4. base16-eighties.dark (default)
5. base16-mocha.dark
6. base16-ocean.dark
7. base16-ocean.light

**Examples:**
```bash
# Use Solarized Dark theme
wedi --theme "Solarized (dark)" myfile.rs

# Use Mocha theme
wedi --theme "base16-mocha.dark" myfile.py

# List all themes
wedi --list-themes
```

**Note:** The default theme is `base16-eighties.dark`. If you don't specify a theme, this will be used automatically.

## Keyboard Shortcuts

The canonical table is [docs/reference/KEYMAP.md](docs/reference/KEYMAP.md).

### Basic Editing

- **Ctrl+S** / **Ctrl+W** / **Alt+W**: Save file (Alt+W for browser-based SSH terminals where Ctrl+W closes the tab)
- **Ctrl+Q**: Quit (press twice if modified)
- **Ctrl+Z**: Undo
- **Ctrl+Y**: Redo
- **Backspace** / **Ctrl+H**: Delete character before cursor or selected text
- **Delete**: Delete character under cursor or selected text
- **Ctrl+D**: Delete current line or selected lines
- **Tab**: Indent (insert 4 spaces or indent selected lines)
- **Shift+Tab**: Unindent (remove up to 4 leading spaces)

### Navigation

- **Arrow Keys**: Move cursor
- **Ctrl+Up** / **Ctrl+Home**: Move to first line
- **Ctrl+Down** / **Ctrl+End**: Move to last line
- **Home** / **Ctrl+Left**: Move to line start
- **End** / **Ctrl+Right**: Move to line end
- **Page Up / Page Down**: Scroll page up/down (cycle through matches in search mode)
- **Ctrl+Page Up / Page Down**: Jump 1/10 of the file
- **Ctrl+G**: Go to line number
- **Mouse Wheel**: Scroll up/down (moves cursor)

### Selection

- **Alt+S**: Toggle selection mode (for terminals without Shift key support)
- **Shift + Arrow Keys**: Select text
- **Shift + Home / End**: Select to line start/end
- **Shift + Page Up / Down**: Select page up/down
- **Shift + Ctrl + Arrows**: Quick select to line/file start/end
- **Ctrl+A**: Select all
- **ESC**: Dismiss one layer per press: message, then selection / selection mode, then search mode

> **Note**: In Alt+S selection mode, all movement keys (arrows, Home/End, Page Up/Down, Ctrl+arrows) will extend selection. Press Alt+S again, ESC, or perform any editing operation to exit selection mode.

### Clipboard

- **Ctrl+C**: Copy (selection or current line)
- **Ctrl+X**: Cut (selection or current line)
- **Ctrl+V**: Paste
- **Alt+C**: Internal Copy (selection or current line)
- **Alt+X**: Internal Cut (selection or current line)
- **Alt+V**: Internal Paste

### Search

- **Ctrl+F**: Find text (shows search dialog with previous search term; jumps to the first match at or after the cursor, wrapping to the top)
- **Ctrl+N** / **F3** / **Page Down**: Smart jump down - next search match in search mode, page down otherwise
- **Ctrl+P** / **Shift+F3** / **Page Up**: Smart jump up - previous search match in search mode, page up otherwise
- **ESC**: Exit search mode (preserves search results)

> **Note**: Search mode is activated when you press Ctrl+F and find matches. While active, all matches are highlighted in the text (the current match in a brighter color). Press ESC to exit search mode and return to normal navigation. The search query and results are preserved until you perform a new search.

### Code

- **Ctrl+/** / **Ctrl+\\** / **Ctrl+K**: Toggle line comment
- **Ctrl+L**: Toggle line numbers (also toggles display mode)
- **Ctrl+O**: Toggle display mode only (wrap ↔ horizontal scroll)
- **Ctrl+T**: Toggle syntax highlighting (On/Off)
- **Ctrl+E**: Reopen with another encoding

### Help

- **F1**: Show in-editor help panel with all keyboard shortcuts (Tab switches to the About page)

## Supported Comment Styles

wedi automatically detects file type and applies appropriate comment style:

- **Rust, C/C++, Java, JavaScript, TypeScript, Go, C#**: `//`
- **Python, Shell, PowerShell, Ruby, YAML, TOML**: `#`
- **SQL, Lua, Haskell**: `--`
- **Batch, CMD**: `REM`
- **Vim**: `"`

Comments are highlighted in green color for better visibility.

## Syntax Highlighting

wedi includes comprehensive syntax highlighting powered by [bat](https://github.com/sharkdp/bat)'s syntax definitions, supporting 219+ programming languages including:

- **System Languages**: Rust, Python, JavaScript, TypeScript, Go, C, C++, Java, C#, Swift, Kotlin, etc.
- **Shell Scripts**: Bash, Zsh, Fish, PowerShell, Batch File, etc.
- **Markup & Data**: JSON, YAML, TOML, XML, HTML, CSS, Markdown, LaTeX, etc.
- **Database**: SQL, GraphQL, etc.
- **Configuration**: Dockerfile, Makefile, Nginx, Git Config, INI, etc.

### Performance

Files of any size are highlighted the same way:

- **Incremental**: The parser state is saved every 64 lines, so scrolling and editing resume from the nearest saved point instead of the start of the file. The first jump far down a large file parses everything above it once
- **Cached**: Highlighted lines are reused until they, or a line above them, change
- **Accurate multi-line syntax**: Comments, strings and heredocs that span lines are colored correctly, however far above the screen they start
- **Very long lines**: Lines over 10,000 bytes (e.g. minified files) are shown without color to stay fast to edit; a comment or string opened inside one does not color the lines after it

Use **Ctrl+T** to toggle syntax highlighting on/off.

## Technical Stack

- **Language**: Rust 2021 Edition
- **Terminal Library**: crossterm (terminal control and event handling)
- **Text Buffer**: ropey (rope-based text buffer)
- **Clipboard**: native — Win32 API on Windows, pbcopy/pbpaste on macOS, wl-clipboard or xclip on Linux
- **CLI Parsing**: pico-args
- **Encodings**: encoding_rs
- **Unicode Support**: unicode-width (proper CJK character handling)
- **Syntax Highlighting**: syntect (syntax highlighting engine)
- **Syntax Definitions**: bat project's syntaxes.bin (219+ language definitions)

## Development

### Build

```bash
cargo build
```

### Run

```bash
cargo run -- <filename>
```

### Test

```bash
cargo test --workspace
```

Architecture and contributor docs start at [CONTEXT.md](CONTEXT.md).

### Release Build

```bash
cargo build --release
```

## License

MIT

### Third-Party Acknowledgments

wedi uses syntax definitions from the [bat](https://github.com/sharkdp/bat) project:

- **Source**: https://github.com/sharkdp/bat
- **File**: `crates/wedi-core/assets/syntaxes.bin` (219+ language definitions)
- **License**: MIT License / Apache License 2.0 (dual licensed)
- **Original Syntax Sources**: Sublime Text Packages (MIT License)

The syntax definitions are embedded in the binary and are used under the terms of the MIT License. We are grateful to the bat project maintainers and the Sublime Text community for their excellent work on syntax definitions.

For complete third-party license information, see the bat project repository.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
