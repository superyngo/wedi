// 註解處理

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum CommentStyle {
    Line(String),          // 單行註解，如 "//"
    Block(String, String), // 塊註解，如 "/*" 和 "*/"
}

pub struct CommentHandler {
    style: Option<CommentStyle>,
}

impl CommentHandler {
    pub fn new() -> Self {
        Self { style: None }
    }

    pub fn detect_from_path(&mut self, path: &Path) {
        let extension = path.extension().and_then(|s| s.to_str());

        self.style = match extension {
            // C-style comments: //
            Some("rs") | Some("c") | Some("cpp") | Some("cc") | Some("cxx") | Some("h")
            | Some("hpp") | Some("java") | Some("js") | Some("ts") | Some("jsx") | Some("tsx")
            | Some("go") | Some("cs") | Some("php") | Some("swift") | Some("kt")
            | Some("scala") | Some("dart") | Some("zig") | Some("proto") | Some("scss")
            | Some("less") => Some(CommentStyle::Line("//".to_string())),
            // Hash/Pound comments: #
            Some("py") | Some("sh") | Some("bash") | Some("zsh") | Some("fish") | Some("rb")
            | Some("pl") | Some("yaml") | Some("yml") | Some("toml") | Some("ps1") | Some("r")
            | Some("conf") | Some("cfg") | Some("env") | Some("mk") | Some("cmake")
            | Some("dockerfile") | Some("nix") | Some("tf") | Some("ex") | Some("exs")
            | Some("jl") => Some(CommentStyle::Line("#".to_string())),
            // SQL-style comments: --
            Some("sql") | Some("lua") | Some("hs") | Some("elm") => {
                Some(CommentStyle::Line("--".to_string()))
            }
            // Batch/CMD comments: REM
            Some("bat") | Some("cmd") => Some(CommentStyle::Line("REM".to_string())),
            // Vim comments: "
            Some("vim") | Some("vimrc") => Some(CommentStyle::Line("\"".to_string())),
            // 無副檔名（Makefile、Dockerfile、.bashrc 等）多為 # 註解
            None => Some(CommentStyle::Line("#".to_string())),
            // 未知副檔名（JSON、HTML、CSS、Markdown…）不猜測，避免插入錯誤的註解符號
            _ => None,
        };
    }

    pub fn toggle_line_comment(&self, line: &str) -> Option<String> {
        if self.is_commented(line) {
            self.remove_comment(line)
        } else {
            self.add_comment(line)
        }
    }

    /// 檢查一行是否已經有註解
    pub fn is_commented(&self, line: &str) -> bool {
        match &self.style {
            Some(CommentStyle::Line(prefix)) => {
                let trimmed = line.trim_start();
                trimmed.starts_with(prefix)
            }
            _ => false,
        }
    }

    /// 添加註解到一行 - 一律使用 "prefix "
    pub fn add_comment(&self, line: &str) -> Option<String> {
        match &self.style {
            Some(CommentStyle::Line(prefix)) => {
                let trimmed = line.trim_start();

                // 如果是空行，不保留前導空格
                if trimmed.is_empty() {
                    Some(format!("{} ", prefix))
                } else {
                    Some(format!("{}{} {}", leading_ws(line), prefix, trimmed))
                }
            }
            _ => None,
        }
    }

    /// 移除註解從一行 - 移除 "prefix " 或 "prefix"
    pub fn remove_comment(&self, line: &str) -> Option<String> {
        match &self.style {
            Some(CommentStyle::Line(prefix)) => {
                let trimmed = line.trim_start();

                if trimmed.starts_with(prefix) {
                    let after_prefix = trimmed.strip_prefix(prefix)?;
                    let uncommented = if after_prefix.starts_with(' ') {
                        after_prefix.strip_prefix(' ').unwrap_or(after_prefix)
                    } else {
                        after_prefix
                    };

                    // 如果取消註解後是空字串，不保留前導空格
                    if uncommented.is_empty() {
                        Some(String::new())
                    } else {
                        Some(format!("{}{}", leading_ws(line), uncommented))
                    }
                } else {
                    Some(line.to_string())
                }
            }
            _ => None,
        }
    }

    pub fn has_comment_style(&self) -> bool {
        self.style.is_some()
    }
}

impl Default for CommentHandler {
    fn default() -> Self {
        Self::new()
    }
}

/// 行首空白（原樣保留 Tab 與空格）
fn leading_ws(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toggle_line_comment() {
        let mut handler = CommentHandler::new();
        assert_eq!(handler.toggle_line_comment("a"), None);
        handler.detect_from_path(Path::new("t.rs"));
        for (line, want) in [
            ("a", "// a"),
            ("\t  a ", "\t  // a "),
            ("", "// "),
            ("   ", "// "),
            ("  // a", "  a"),
            ("  //a", "  a"),
            ("//  a", " a"),
            ("  //", ""),
            ("  // ", ""),
            ("/// a", "/ a"),
        ] {
            assert_eq!(
                handler.toggle_line_comment(line).as_deref(),
                Some(want),
                "{line:?}"
            );
        }
    }
}
