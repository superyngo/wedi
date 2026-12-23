mod history;
mod rope_buffer;

pub use rope_buffer::RopeBuffer;

#[derive(Debug, Clone)]
pub struct EncodingConfig {
    pub read_encoding: Option<&'static encoding_rs::Encoding>,
    pub save_encoding: Option<&'static encoding_rs::Encoding>,
}

/// 解析編碼標籤字串為編碼（命令列參數與 Ctrl+E 對話框共用的單一來源）
pub fn parse_encoding_label(label: &str) -> Option<&'static encoding_rs::Encoding> {
    match label.to_lowercase().as_str() {
        "utf-8" | "utf8" => Some(encoding_rs::UTF_8),
        "utf-16le" | "utf16le" => Some(encoding_rs::UTF_16LE),
        "utf-16be" | "utf16be" => Some(encoding_rs::UTF_16BE),
        "gbk" | "cp936" => Some(encoding_rs::GBK),
        "shift-jis" | "shift_jis" | "sjis" => Some(encoding_rs::SHIFT_JIS),
        "big5" | "cp950" => encoding_rs::Encoding::for_label(b"big5"),
        "cp1252" | "windows-1252" => Some(encoding_rs::WINDOWS_1252),
        _ => encoding_rs::Encoding::for_label(label.as_bytes()),
    }
}

/// Main encoding labels, most common first; the status bar may cut off the end of the list.
const MAIN_ENCODING_LABELS: [&str; 6] = ["utf-8", "utf-16le", "big5", "gbk", "shift-jis", "cp1252"];

/// Error text for a label [`parse_encoding_label`] doesn't know; lists the main encodings.
pub fn unsupported_encoding_message(label: &str) -> String {
    format!(
        "Unsupported encoding: {} (try {}, ...)",
        label,
        MAIN_ENCODING_LABELS.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_listed_encodings_are_supported() {
        for label in MAIN_ENCODING_LABELS {
            assert!(parse_encoding_label(label).is_some(), "{label}");
        }
        assert!(parse_encoding_label("utf").is_none());
    }
}
