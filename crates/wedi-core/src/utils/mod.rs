mod ansi_slice;

pub use ansi_slice::slice_ansi_text;

use std::sync::atomic::{AtomicBool, Ordering};
use unicode_width::UnicodeWidthChar;

/// 全局調試模式標誌，支持運行時通過 --debug 參數啟用
static DEBUG_MODE: AtomicBool = AtomicBool::new(false);

/// 設置調試模式
pub fn set_debug_mode(enabled: bool) {
    DEBUG_MODE.store(enabled, Ordering::Relaxed);
}

/// 檢查是否啟用調試模式
pub fn is_debug_mode() -> bool {
    DEBUG_MODE.load(Ordering::Relaxed)
}

/// Path of the debug log written when debug mode (`--debug`) is on.
pub fn debug_log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("wedi-debug.log")
}

/// 寫入一行調試日誌到檔案（不可寫 stderr：TUI 執行中會破壞畫面）
#[doc(hidden)]
pub fn write_debug_log(args: std::fmt::Arguments) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(debug_log_path())
    {
        let _ = writeln!(file, "[DEBUG] {}", args);
    }
}

/// Debug logging, enabled with `--debug`; appends to [`debug_log_path`].
///
/// Takes the same arguments as `println!`.
#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::utils::is_debug_mode() {
            $crate::utils::write_debug_log(format_args!($($arg)*));
        }
    };
}

/// Terminal columns taken by one character: 2 for wide (CJK) characters,
/// the editor's tab width (4) for a tab, 1 for anything without a defined width.
///
/// The one width rule for layout, cursor, rendering, and dialogs.
pub fn display_width(ch: char) -> usize {
    if ch == '\t' {
        crate::view::TAB_WIDTH
    } else {
        UnicodeWidthChar::width(ch).unwrap_or(1)
    }
}

/// Append `ch` as it may be shown on the terminal, [`display_width`] columns wide.
///
/// Tabs become spaces. Control characters become visible symbols (`ESC` -> `␛`), because the
/// terminal would run them as commands: file content could set its title or its clipboard.
/// Everything printed from a file, a path or a message goes through here.
pub fn push_visible(out: &mut String, ch: char) {
    match ch {
        '\t' => out.extend(std::iter::repeat_n(' ', crate::view::TAB_WIDTH)),
        '\0'..='\x1f' => out.push(char::from_u32(0x2400 + ch as u32).unwrap_or('\u{FFFD}')),
        '\x7f' => out.push('\u{2421}'),
        '\u{80}'..='\u{9f}' => out.push('\u{FFFD}'),
        _ => out.push(ch),
    }
}

/// [`push_visible`] over a string.
pub fn visible_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    s.chars().for_each(|ch| push_visible(&mut out, ch));
    out
}

/// Sum of [`display_width`] over a string.
pub fn visual_width(s: &str) -> usize {
    s.chars().map(display_width).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_display_width_is_one_rule() {
        // 稽核 F29：寬度規則集中在一處；Tab 與版面一致計 4 欄
        assert_eq!(display_width('a'), 1);
        assert_eq!(display_width('中'), 2);
        assert_eq!(display_width('\t'), 4);
        assert_eq!(display_width('\u{7}'), 1);
        assert_eq!(visual_width("a\t中"), 7);
    }

    #[test]
    fn test_control_chars_become_visible_with_the_same_width() {
        // B25：控制字元不可原樣送到終端，且替換後寬度不變（版面與游標不位移）
        for ch in ('\0'..='\u{a0}').chain(['中', '\u{202e}']) {
            let shown = visible_text(&ch.to_string());
            assert!(!shown.chars().any(char::is_control), "{ch:?}");
            assert_eq!(visual_width(&shown), display_width(ch), "{ch:?}");
        }
        assert_eq!(
            visible_text("a\x1b]2;x\x07\t\x7f\u{9b}中"),
            "a␛]2;x␇    ␡\u{FFFD}中"
        );
    }
}
