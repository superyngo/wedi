use anyhow::Result;
use std::path::Path;
use wedi_core::{
    buffer::{parse_encoding_label, unsupported_encoding_message, EncodingConfig, RopeBuffer},
    comment::CommentHandler,
    cursor::Cursor,
    keymap::{handle_key_event, Command, Direction},
    search::Search,
    terminal::{InputEvent, Terminal},
    utils::visual_width,
    view::{Selection, View},
};

// 測試改用假的剪貼簿，避免動到使用者真正的剪貼簿
#[cfg(test)]
use tests::ClipboardManager;
#[cfg(not(test))]
use wedi_core::clipboard::ClipboardManager;

#[cfg(feature = "syntax-highlighting")]
use wedi_core::highlight::{HighlightCache, HighlightConfig, HighlightEngine};

/// 每一幀最多花多少時間解析語法；超過時先顯示純文字，空閒時再上色
#[cfg(feature = "syntax-highlighting")]
const HIGHLIGHT_BUDGET: std::time::Duration = std::time::Duration::from_millis(30);

pub struct Editor {
    buffer: RopeBuffer,
    cursor: Cursor,
    view: View,
    terminal: Terminal,
    clipboard: ClipboardManager,
    internal_clipboard: String, // 內部剪貼簿作為後備
    line_copy: Option<String>,  // 最近一次「無選取複製整行」的內容；只有貼上相同文字時才整行貼上
    search: Search,
    search_mode: bool, // 搜尋模式開關（Ctrl+F 開啟，ESC 關閉）
    comment_handler: CommentHandler,
    should_quit: bool,
    selection: Option<Selection>,
    selection_mode: bool, // F1 選擇模式開關
    message: Option<String>,
    quit_pending: bool,         // 有未存修改時已按過一次 Ctrl+Q
    save_armed: Option<String>, // 已顯示的存檔警告；緊接著再按一次 Ctrl+S 才存檔
    debug_mode: bool,

    // 語法高亮（可選功能）
    #[cfg(feature = "syntax-highlighting")]
    pub(crate) highlight_engine: Option<HighlightEngine>,
    #[cfg(feature = "syntax-highlighting")]
    pub(crate) highlight_cache: HighlightCache,
    #[cfg(feature = "syntax-highlighting")]
    highlight_enabled: bool,
}

/// 解碼有損時的狀態列警告
fn lossy_warning(buffer: &RopeBuffer) -> String {
    format!(
        "Invalid {} bytes shown as \u{FFFD}; saving loses them (Ctrl+E: encoding).",
        buffer.read_encoding().name()
    )
}

/// 存檔會遺失資料時的警告：檔案被其他程式改過，或解碼有損
fn save_warning(buffer: &RopeBuffer) -> Option<String> {
    let changed = buffer
        .changed_on_disk()
        .then(|| "File changed on disk.".to_string());
    let lossy = buffer.is_lossy().then(|| lossy_warning(buffer));
    match (changed, lossy) {
        (Some(changed), Some(lossy)) => Some(format!("{changed} {lossy}")),
        (changed, lossy) => changed.or(lossy),
    }
}

/// 會修改緩衝區內容的命令
fn edits_buffer(command: &Command) -> bool {
    matches!(
        command,
        Command::Insert(_)
            | Command::PasteText(_)
            | Command::Backspace
            | Command::Delete
            | Command::DeleteLine
            | Command::Indent
            | Command::Unindent
            | Command::Cut
            | Command::CutInternal
            | Command::Paste
            | Command::PasteInternal
            | Command::Undo
            | Command::Redo
            | Command::ToggleComment
    )
}

impl Editor {
    pub fn new(
        file_path: Option<&Path>,
        debug_mode: bool,
        encoding_config: &EncodingConfig,
        #[cfg(feature = "syntax-highlighting")] theme: Option<&str>,
        #[cfg(feature = "syntax-highlighting")] language: Option<&str>,
    ) -> Result<Self> {
        let terminal = Terminal::new()?;
        #[cfg(feature = "syntax-highlighting")]
        return Self::with_terminal(
            terminal,
            file_path,
            debug_mode,
            encoding_config,
            theme,
            language,
        );
        #[cfg(not(feature = "syntax-highlighting"))]
        Self::with_terminal(terminal, file_path, debug_mode, encoding_config)
    }

    /// 以指定的 Terminal 建立編輯器（測試時可傳入固定尺寸的 Terminal）
    fn with_terminal(
        terminal: Terminal,
        file_path: Option<&Path>,
        debug_mode: bool,
        encoding_config: &EncodingConfig,
        #[cfg(feature = "syntax-highlighting")] theme: Option<&str>,
        #[cfg(feature = "syntax-highlighting")] language: Option<&str>,
    ) -> Result<Self> {
        let buffer = if let Some(path) = file_path {
            // 使用新的方法，支持指定編碼
            RopeBuffer::from_file_with_encoding(path, encoding_config)?
        } else {
            let mut buffer = RopeBuffer::new();
            // 如果指定了讀取編碼，設置編碼
            if let Some(enc) = encoding_config.read_encoding {
                wedi_core::debug_log!(
                    "Editor::new() - Setting read_encoding from config: {}",
                    enc.name()
                );
                buffer.set_read_encoding(enc);
            }
            // 如果指定了存檔編碼，設置存檔編碼
            if let Some(enc) = encoding_config.save_encoding {
                wedi_core::debug_log!(
                    "Editor::new() - Setting save_encoding from config: {}",
                    enc.name()
                );
                buffer.set_save_encoding(enc);
            }

            wedi_core::debug_log!(
                "Editor::new() - Final buffer save_encoding: {}",
                if let Some(enc) = encoding_config.save_encoding {
                    enc.name()
                } else if let Some(enc) = encoding_config.read_encoding {
                    enc.name()
                } else {
                    "system default"
                }
            );

            buffer
        };

        let mut view = View::new(&terminal);
        view.set_debug_ruler(debug_mode);
        let clipboard = ClipboardManager::new()?;

        let mut comment_handler = CommentHandler::new();
        if let Some(path) = file_path {
            comment_handler.detect_from_path(path);
        }

        // 啟動時的警告改顯示在狀態列（stderr 會被 TUI 蓋掉）
        #[allow(unused_mut)]
        let mut startup_warning: Option<String> = None;

        // 語法高亮初始化
        #[cfg(feature = "syntax-highlighting")]
        let (highlight_engine, highlight_cache) = {
            let mut config = HighlightConfig::default();

            // 如果提供了自定義主題，使用它；否則使用默認主題
            if let Some(custom_theme) = theme {
                config.theme = custom_theme.to_string();
            }

            let mut engine = if config.enabled {
                HighlightEngine::new(Some(&config.theme), config.true_color).ok()
            } else {
                None
            };

            // 設定語法類型：優先使用命令列指定的語言，否則從檔案路徑自動檢測
            if let Some(ref mut eng) = engine.as_mut() {
                if let Some(lang) = language {
                    // 使用者指定了語言，嘗試設定
                    if let Err(e) = eng.set_syntax_by_name(lang) {
                        startup_warning = Some(format!("Warning: {}", e));
                        // 失敗時回退到自動檢測
                        if let Some(path) = file_path {
                            eng.set_file(Some(path));
                        }
                    }
                } else if let Some(path) = file_path {
                    // 沒有指定語言，從檔案路徑自動檢測
                    eng.set_file(Some(path));
                }
            }

            (engine, HighlightCache::new())
        };

        // 解碼有無效位元組：開檔即在狀態列警告
        let message = buffer
            .is_lossy()
            .then(|| lossy_warning(&buffer))
            .or(startup_warning);

        Ok(Self {
            buffer,
            cursor: Cursor::new(),
            view,
            terminal,
            clipboard,
            internal_clipboard: String::new(), // 初始化內部剪貼簿
            line_copy: None,
            search: Search::new(),
            search_mode: false, // 預設關閉搜尋模式
            comment_handler,
            should_quit: false,
            selection: None,
            selection_mode: false, // 預設關閉選擇模式
            message,
            quit_pending: false,
            save_armed: None,
            debug_mode,

            #[cfg(feature = "syntax-highlighting")]
            highlight_engine,
            #[cfg(feature = "syntax-highlighting")]
            highlight_cache,
            #[cfg(feature = "syntax-highlighting")]
            highlight_enabled: true, // 預設啟用語法高亮
        })
    }

    pub fn run(&mut self) -> Result<()> {
        Terminal::enter_raw_mode()?;
        Terminal::clear_screen()?;

        while !self.should_quit {
            let debug_info = if self.debug_mode {
                Some(self.get_debug_info())
            } else {
                None
            };

            // ⚠️ 重要：在計算高亮之前先更新 offset_row
            // 避免跳頁後 highlighted_lines 使用舊的 offset_row
            let has_debug_ruler = self.debug_mode;
            self.view
                .scroll_if_needed(&self.cursor, &self.buffer, has_debug_ruler);

            // 獲取語法高亮行；None 表示來不及解析，這一幀先顯示純文字
            #[cfg(feature = "syntax-highlighting")]
            let highlighted_lines = self.get_highlighted_lines();

            // 搜尋模式下傳入匹配位置供渲染高亮
            let search_highlight = if self.search_mode && self.search.match_count() > 0 {
                Some(wedi_core::SearchHighlight {
                    matches: self.search.get_matches(),
                    query_len: self.search.get_query().len(),
                    current: self.search.current_index(),
                })
            } else {
                None
            };

            self.view.render(
                &self.buffer,
                &self.cursor,
                self.selection.as_ref(),
                search_highlight.as_ref(),
                if self.debug_mode {
                    debug_info.as_deref()
                } else {
                    self.message.as_deref()
                },
                #[cfg(feature = "syntax-highlighting")]
                highlighted_lines.as_ref(),
            )?;

            // 尚未上色：沒有輸入時繼續解析，完成後重畫
            #[cfg(feature = "syntax-highlighting")]
            let input = if highlighted_lines.is_none() {
                match self.highlight_until_input()? {
                    Some(input) => input,
                    None => continue,
                }
            } else {
                Terminal::read_input()?
            };
            #[cfg(not(feature = "syntax-highlighting"))]
            let input = Terminal::read_input()?;

            // InputEvent 支援 Bracketed Paste
            match input {
                InputEvent::Key(key_event) => {
                    if let Some(command) = handle_key_event(key_event, self.selection_mode) {
                        self.handle_command(command)?;
                    }
                }
                InputEvent::Paste(text) => {
                    // 直接處理貼上的文字
                    self.handle_command(Command::PasteText(text))?;
                }
                InputEvent::Resize => self.handle_command(Command::Resize)?,
            }

            // 對話框取走了 Resize 事件：同步編輯器尺寸
            if crate::dialog::take_resized() {
                self.handle_command(Command::Resize)?;
            }
        }

        Terminal::exit_raw_mode()?;
        Ok(())
    }

    /// 執行一個命令；命令內的所有編輯構成一個撤銷群組
    fn handle_command(&mut self, command: Command) -> Result<()> {
        self.buffer.begin_group();
        let result = self.dispatch_command(command);
        self.buffer.end_group();
        result
    }

    fn dispatch_command(&mut self, command: Command) -> Result<()> {
        // 任何非 Quit 的命令都取消待確認的退出
        if !matches!(command, Command::Quit) {
            self.quit_pending = false;
        }
        if !matches!(command, Command::Save) {
            self.save_armed = None;
        }

        // 修改緩衝區的命令會使搜尋匹配位置失效：先退出搜尋模式（保留查詢字串）
        if self.search_mode && edits_buffer(&command) {
            self.search_mode = false;
        }
        // 空選取等同沒有選取：編輯前清掉，否則會留下過期的選取起點
        if edits_buffer(&command) && !self.has_selection() {
            self.selection = None;
        }

        match command {
            // 編輯
            Command::Insert(ch) => self.insert_char(ch),
            Command::Backspace => self.backspace(),
            Command::Delete => self.delete_forward(),
            Command::DeleteLine => self.delete_lines(),
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::ToggleComment => self.toggle_comment(),
            Command::Indent => self.indent(),
            Command::Unindent => self.unindent(),

            // 光標移動
            Command::MoveUp => self.move_cursor(Direction::Up),
            Command::MoveDown => self.move_cursor(Direction::Down),
            Command::MoveLeft => self.move_cursor(Direction::Left),
            Command::MoveRight => self.move_cursor(Direction::Right),
            Command::MoveHome => self.move_cursor(Direction::Home),
            Command::MoveEnd => self.move_cursor(Direction::End),
            Command::PageUp => self.move_cursor(Direction::PageUp),
            Command::PageDown => self.move_cursor(Direction::PageDown),
            Command::MoveToFileStart => self.move_cursor(Direction::FileStart),
            Command::MoveToFileEnd => self.move_cursor(Direction::FileEnd),
            Command::JumpTenthUp => self.move_cursor(Direction::TenthUp),
            Command::JumpTenthDown => self.move_cursor(Direction::TenthDown),
            Command::GoToLine => self.prompt_go_to_line(),

            // 選擇操作
            Command::ExtendSelection(direction) => self.extend_selection(direction),
            Command::SelectAll => self.select_all(),
            Command::ToggleSelectionMode => self.toggle_selection_mode(),
            Command::ClearMessage => self.dismiss(),

            // 剪貼板操作（Internal 版本僅使用內部剪貼簿）
            Command::Copy => self.do_copy(true),
            Command::Cut => self.do_cut(true),
            Command::Paste => self.do_paste(true),
            Command::CopyInternal => self.do_copy(false),
            Command::CutInternal => self.do_cut(false),
            Command::PasteInternal => self.do_paste(false),
            Command::PasteText(text) => self.paste_bracketed(text),

            // 文件操作
            Command::Save => self.save(),
            Command::Quit => self.quit(),
            Command::ChangeEncoding => self.prompt_change_encoding(),

            // 搜索；沒有搜尋模式時等同翻頁
            Command::Find => self.prompt_find(),
            Command::FindNext if self.has_matches() => self.find_next(),
            Command::FindNext => self.move_cursor(Direction::PageDown),
            Command::FindPrev if self.has_matches() => self.find_prev(),
            Command::FindPrev => self.move_cursor(Direction::PageUp),

            // 視圖控制
            Command::Resize => self.resize()?,
            Command::ToggleLineNumbers => {
                self.view.toggle_line_numbers();
                self.resync_cursor();
            }
            Command::ToggleDisplayMode => self.toggle_display_mode(),
            #[cfg(feature = "syntax-highlighting")]
            Command::ToggleSyntaxHighlight => self.toggle_syntax_highlight(),
            Command::ShowHelp => self.show_help(),
        }

        Ok(())
    }

    // ── 編輯 ──

    fn insert_char(&mut self, ch: char) {
        if self.has_selection() {
            self.delete_selection();
        }

        let pos = self.cursor.char_position(&self.buffer);
        if ch == '\n' {
            // 沿用檔案的行尾符號（CRLF 檔案插入 \r\n）
            let eol = self.buffer.line_ending();
            self.buffer.insert(pos, eol);
        } else {
            self.buffer.insert_char(pos, ch);
        }

        // 優化：僅失效當前行（除非是換行符，需要重建整個緩存）
        if ch == '\n' {
            self.view.invalidate_cache(); // 換行影響多行佈局
            self.cursor.row += 1;
            self.cursor.reset_to_line_start();
        } else {
            self.view.invalidate_line(self.cursor.row); // 僅失效當前行
            self.cursor.set_position(
                &self.buffer,
                &self.view,
                self.cursor.row,
                self.cursor.col + 1,
            );
        }

        self.selection = None;
        self.selection_mode = false; // 輸入後關閉選擇模式
    }

    fn backspace(&mut self) {
        if self.has_selection() {
            self.delete_selection();
        } else if self.cursor.col > 0 {
            // 行內刪除
            let new_col = self.cursor.col - 1;
            let pos = self.buffer.line_to_char(self.cursor.row) + new_col;
            self.buffer.delete_char(pos);
            self.view.invalidate_line(self.cursor.row); // 僅失效當前行
            self.cursor
                .set_position(&self.buffer, &self.view, self.cursor.row, new_col);
        } else if self.cursor.row > 0 {
            // 刪除換行符，合併到上一行
            let new_row = self.cursor.row - 1;
            let prev_line_len = self
                .buffer
                .get_line_content(new_row)
                .trim_end_matches(['\n', '\r'])
                .chars()
                .count();

            // 一次刪除整個換行符（\n 或 \r\n）
            let pos = self.buffer.line_to_char(new_row) + prev_line_len;
            let end = self.buffer.line_to_char(self.cursor.row);
            self.buffer.delete_range(pos, end);
            self.view.invalidate_cache(); // 行合併影響多行

            self.cursor
                .set_position(&self.buffer, &self.view, new_row, prev_line_len);
        }
        self.selection_mode = false; // 刪除後關閉選擇模式
    }

    fn delete_forward(&mut self) {
        if self.has_selection() {
            self.delete_selection();
        } else {
            let pos = self.cursor.char_position(&self.buffer);
            let line_content = self.buffer.get_line_content(self.cursor.row);
            let at_line_end =
                self.cursor.col >= line_content.trim_end_matches(['\n', '\r']).chars().count();

            if at_line_end {
                // 一次刪除整個換行符（\n 或 \r\n）
                let end = if self.cursor.row + 1 < self.buffer.line_count() {
                    self.buffer.line_to_char(self.cursor.row + 1)
                } else {
                    self.buffer.len_chars()
                };
                self.buffer.delete_range(pos, end);
            } else {
                self.buffer.delete_char(pos);
            }

            // 優化：如果在行尾刪除（會合併下一行），需要完全失效；否則僅失效當前行
            if at_line_end {
                self.view.invalidate_cache(); // 行合併影響多行
            } else {
                self.view.invalidate_line(self.cursor.row); // 僅失效當前行
            }
        }
        self.selection_mode = false; // 刪除後關閉選擇模式
    }

    fn delete_lines(&mut self) {
        if self.has_selection() {
            // 選取模式下刪除所有包含選取的整行
            if let Some(sel) = self.selection {
                let (start_row, _) = sel.start.min(sel.end);
                let (end_row, _) = sel.start.max(sel.end);

                // 從後往前刪除，避免行號變化影響
                for row in (start_row..=end_row).rev() {
                    if row < self.buffer.line_count() {
                        self.buffer.delete_line(row);
                    }
                }

                self.view.invalidate_cache();

                // 確保光標在有效範圍內
                self.cursor.row = start_row.min(self.buffer.line_count().saturating_sub(1));
                self.cursor.reset_to_line_start();
                self.selection = None;
            }
        } else {
            self.delete_current_line();
        }
        self.selection_mode = false; // 刪除後關閉選擇模式
    }

    /// 刪除游標所在的整行，游標移到接替該行的行首
    fn delete_current_line(&mut self) {
        // 記錄是否在最後一行
        let was_last_line = self.cursor.row == self.buffer.line_count() - 1;

        self.buffer.delete_line(self.cursor.row);
        self.view.invalidate_cache();

        // 如果刪除的是最後一行且不是唯一一行，光標上移
        if was_last_line && self.cursor.row > 0 {
            self.cursor.row -= 1;
        }

        // 確保光標在有效範圍內
        if self.cursor.row >= self.buffer.line_count() && self.buffer.line_count() > 0 {
            self.cursor.row = self.buffer.line_count() - 1;
        }

        self.cursor.reset_to_line_start();
    }

    fn undo(&mut self) {
        let pos = self.buffer.undo();
        self.after_history_step(pos, "Undo", "Nothing to undo");
    }

    fn redo(&mut self) {
        let pos = self.buffer.redo();
        self.after_history_step(pos, "Redo", "Nothing to redo");
    }

    /// 撤銷/重做之後：將光標移動到操作的位置
    fn after_history_step(&mut self, pos: Option<usize>, done: &str, nothing: &str) {
        let Some(pos) = pos else {
            self.message = Some(nothing.to_string());
            return;
        };
        self.view.invalidate_cache();
        let row = self.buffer.char_to_line(pos);
        let col = pos - self.buffer.line_to_char(row);

        self.cursor.set_position(&self.buffer, &self.view, row, col);
        self.selection = None;
        self.message = Some(done.to_string());
    }

    fn toggle_comment(&mut self) {
        if !self.comment_handler.has_comment_style() {
            self.message = Some("No comment style for this file type".to_string());
        } else if let Some((start_row, end_row)) = self.selected_rows() {
            self.toggle_comment_rows(start_row, end_row);
        } else {
            // 單行：直接切換註解
            let line_content = self.buffer.get_line_content(self.cursor.row);
            if let Some(new_line) = self.comment_handler.toggle_line_comment(&line_content) {
                self.replace_line(self.cursor.row, &line_content, &new_line);
                self.view.invalidate_cache();
                // 取消註解會縮短該行：游標不可超出行尾
                let row = self.cursor.row;
                let col = self.cursor.col.min(self.line_len(row));
                self.cursor.set_position(&self.buffer, &self.view, row, col);
                self.message = Some("Toggled comment".to_string());
            }
        }
    }

    /// 多行選擇的智能切換：有任何一行沒註解就全部加註解，否則全部取消註解
    fn toggle_comment_rows(&mut self, start_row: usize, end_row: usize) {
        let should_add_comment = (start_row..=end_row).any(|row| {
            !self
                .comment_handler
                .is_commented(&self.buffer.get_line_content(row))
        });

        // 從後往前處理，避免行號變化
        for row in (start_row..=end_row).rev() {
            let line_content = self.buffer.get_line_content(row);

            let new_line = if !should_add_comment {
                self.comment_handler.remove_comment(&line_content)
            } else if self.comment_handler.is_commented(&line_content) {
                // 已經有註解的保持不變
                Some(line_content.clone())
            } else {
                self.comment_handler.add_comment(&line_content)
            };

            if let Some(new_line) = new_line {
                self.replace_line(row, &line_content, &new_line);
            }
        }

        self.finish_block_edit(start_row, end_row);

        let action = if should_add_comment {
            "Added"
        } else {
            "Removed"
        };
        self.message = Some(format!("{} comments", action));
    }

    /// 以 new_line 取代整行，保留原行尾符號
    fn replace_line(&mut self, row: usize, old_line: &str, new_line: &str) {
        let line_start = self.buffer.line_to_char(row);
        let line_end = if row + 1 < self.buffer.line_count() {
            self.buffer.line_to_char(row + 1)
        } else {
            self.buffer.len_chars()
        };
        self.buffer.delete_range(line_start, line_end);

        let eol = &old_line[old_line.trim_end_matches(['\n', '\r']).len()..];
        let new_line = format!("{}{}", new_line.trim_end_matches(['\n', '\r']), eol);
        self.buffer.insert(line_start, &new_line);
    }

    /// 縮排（Tab 鍵）
    fn indent(&mut self) {
        if let Some((start_row, end_row)) = self.selected_rows() {
            // 多行選擇：對每行添加 4 個空格；從後往前處理，避免行號變化
            for row in (start_row..=end_row).rev() {
                let line_start = self.buffer.line_to_char(row);
                self.buffer.insert(line_start, "    ");
            }
            self.finish_block_edit(start_row, end_row);
        } else {
            // 單行：在光標位置插入 4 個空格
            let pos = self.cursor.char_position(&self.buffer);
            self.buffer.insert(pos, "    ");
            self.view.invalidate_cache();
            self.cursor.col += 4;
            self.resync_cursor();
        }
    }

    /// 退位（Shift+Tab 鍵）
    fn unindent(&mut self) {
        let leading_spaces =
            |chars: &mut dyn Iterator<Item = char>| chars.take_while(|&c| c == ' ').take(4).count();

        if let Some((start_row, end_row)) = self.selected_rows() {
            // 多行選擇：對每行刪除最多 4 個前導空格；從後往前處理，避免行號變化
            for row in (start_row..=end_row).rev() {
                let line_content = self.buffer.get_line_content(row);
                let spaces_to_remove = leading_spaces(&mut line_content.chars());

                if spaces_to_remove > 0 {
                    let line_start = self.buffer.line_to_char(row);
                    self.buffer
                        .delete_range(line_start, line_start + spaces_to_remove);
                }
            }
            self.finish_block_edit(start_row, end_row);
        } else {
            // 單行：刪除光標前最多 4 個空格
            let line_content = self.buffer.get_line_content(self.cursor.row);
            let before_cursor: String = line_content.chars().take(self.cursor.col).collect();
            let spaces_to_remove = leading_spaces(&mut before_cursor.chars().rev());

            if spaces_to_remove > 0 {
                let pos = self.cursor.char_position(&self.buffer);
                self.buffer.delete_range(pos - spaces_to_remove, pos);
                self.view.invalidate_cache();
                self.cursor.col -= spaces_to_remove;
                self.resync_cursor();
            }
        }
    }

    /// 多行改寫後：保留選擇狀態，但改為整行範圍（舊欄位在改寫後已失效）
    fn finish_block_edit(&mut self, start_row: usize, end_row: usize) {
        self.view.invalidate_cache();
        self.select_whole_lines(start_row, end_row);
        self.cursor
            .set_position(&self.buffer, &self.view, start_row, 0);
    }

    // ── 光標移動與選擇 ──

    /// 移動光標並清除選取
    fn move_cursor(&mut self, direction: Direction) {
        self.step_cursor(direction);
        self.selection = None;
    }

    fn step_cursor(&mut self, direction: Direction) {
        let page_rows = self.view.get_effective_screen_rows(self.debug_mode);
        let (buffer, view) = (&self.buffer, &self.view);
        match direction {
            Direction::Up => self.cursor.move_up(buffer, view),
            Direction::Down => self.cursor.move_down(buffer, view),
            Direction::Left => self.cursor.move_left(buffer, view),
            Direction::Right => self.cursor.move_right(buffer, view),
            Direction::Home => self.cursor.move_to_line_start(),
            Direction::End => self.cursor.move_to_line_end(buffer, view),
            Direction::FileStart => self.cursor.move_to_file_start(view),
            Direction::FileEnd => self.cursor.move_to_file_end(buffer, view),
            Direction::PageUp => self.cursor.move_page_up(buffer, view, page_rows),
            Direction::PageDown => self.cursor.move_page_down(buffer, view, page_rows),
            Direction::TenthUp => self.jump_tenth(true),
            Direction::TenthDown => self.jump_tenth(false),
        }
    }

    /// 取消選取並關閉選擇模式
    fn clear_selection(&mut self) {
        self.selection = None;
        self.selection_mode = false;
    }

    /// 沒有選取時，在光標處建立空選取
    fn start_selection(&mut self) {
        let here = (self.cursor.row, self.cursor.col);
        self.selection.get_or_insert(Selection {
            start: here,
            end: here,
        });
    }

    fn extend_selection(&mut self, direction: Direction) {
        self.start_selection();
        self.step_cursor(direction);
        if let Some(sel) = &mut self.selection {
            sel.end = (self.cursor.row, self.cursor.col);
        }
    }

    fn select_all(&mut self) {
        let last_line = self.buffer.line_count().saturating_sub(1);
        self.select_whole_lines(0, last_line);
        let col = self.line_len(last_line);
        self.cursor
            .set_position(&self.buffer, &self.view, last_line, col);
    }

    fn toggle_selection_mode(&mut self) {
        self.selection_mode = !self.selection_mode;
        if self.selection_mode {
            self.start_selection();
        }
        self.message = Some(format!(
            "Selection Mode: {}",
            if self.selection_mode { "ON" } else { "OFF" }
        ));
    }

    /// ESC 一次只剝一層：訊息 → 選取/選擇模式 → 搜尋模式
    fn dismiss(&mut self) {
        if self.message.is_some() {
            self.message = None;
        } else if self.selection.is_some() || self.selection_mode {
            self.clear_selection();
        } else {
            self.search_mode = false; // 關閉搜尋模式（保留搜尋結果）
        }
    }

    fn prompt_go_to_line(&mut self) {
        if let Ok(Some(input)) = crate::dialog::prompt("Go to line:", self.terminal.size()) {
            self.go_to_line(&input);
        }
    }

    fn go_to_line(&mut self, input: &str) {
        let Ok(line_num) = input.trim().parse::<usize>() else {
            self.message = Some("Please enter a valid number".to_string());
            return;
        };
        if line_num > 0 && line_num <= self.buffer.line_count() {
            self.cursor
                .set_position(&self.buffer, &self.view, line_num - 1, 0);
            self.clear_selection();
            self.message = Some(format!("Jumped to line {}", line_num));
        } else {
            self.message = Some(format!("Invalid line number: {}", line_num));
        }
    }

    // ── 文件操作 ──

    fn save(&mut self) {
        let warning = save_warning(&self.buffer);
        if warning.is_some() && self.save_armed != warning {
            self.message = warning
                .as_ref()
                .map(|w| format!("{w} Ctrl+S again: save anyway"));
            self.save_armed = warning;
        } else if let Err(e) = self.buffer.save() {
            self.message = Some(format!("Save failed: {}", e));
        } else {
            self.save_armed = None;
            self.message = Some("File saved".to_string());
        }
    }

    fn quit(&mut self) {
        if self.buffer.is_modified() {
            if self.quit_pending {
                // 第二次按 Ctrl+Q，強制退出
                self.should_quit = true;
            } else {
                // 第一次按 Ctrl+Q，顯示警告
                self.quit_pending = true;
                self.message = Some(
                    "Unsaved changes! Press Ctrl+Q again to force quit, or Ctrl+S to save"
                        .to_string(),
                );
            }
        } else {
            self.should_quit = true;
        }
    }

    fn prompt_change_encoding(&mut self) {
        let size = self.terminal.size();
        let Ok(Some(label)) = crate::dialog::prompt("Change encoding to:", size) else {
            return;
        };
        let Some(encoding) = parse_encoding_label(&label) else {
            self.message = Some(unsupported_encoding_message(&label));
            return;
        };
        // 重新載入會丟失未保存的修改：先確認
        if !self.buffer.is_new_file()
            && self.buffer.is_modified()
            && !crate::dialog::confirm("Unsaved changes will be lost. Continue?", size)
                .unwrap_or(false)
        {
            return;
        }
        self.apply_encoding(encoding);
    }

    /// 以新編碼重新載入檔案（丟棄未保存的修改）；尚未存在的新檔只設定編碼
    fn apply_encoding(&mut self, encoding: &'static encoding_rs::Encoding) {
        if self.buffer.is_new_file() {
            self.buffer.change_encoding(encoding);
            self.message = Some(format!(
                "Encoding set to {} (will be used on save)",
                encoding.name()
            ));
            return;
        }
        if let Err(e) = self.buffer.reload_with_encoding(encoding) {
            self.message = Some(format!("Failed to reload file: {}", e));
            return;
        }
        // 重新載入成功：重置游標，舊的選取與匹配位置已失效
        self.cursor = Cursor::new();
        self.clear_selection();
        self.search_mode = false;
        self.view.invalidate_cache();
        let used = self.buffer.read_encoding();
        self.message = Some(if self.buffer.is_lossy() {
            lossy_warning(&self.buffer)
        } else if used != encoding {
            format!(
                "File has a {} byte-order mark; {} not used (file reloaded)",
                used.name(),
                encoding.name()
            )
        } else {
            format!("Encoding changed to {} (file reloaded)", encoding.name())
        });
    }

    // ── 搜索 ──

    fn has_matches(&self) -> bool {
        self.search_mode && self.search.match_count() > 0
    }

    fn prompt_find(&mut self) {
        // 使用上次的搜索詞作為預設值
        if let Ok(Some(query)) = crate::dialog::prompt_with_default(
            "Search:",
            self.search.get_query(),
            self.terminal.size(),
        ) {
            self.find(&query);
        }
    }

    /// 搜尋並跳到游標之後（含）的第一個匹配，沒有則回到檔首；空查詢不做任何事
    fn find(&mut self, query: &str) {
        if query.is_empty() {
            return;
        }
        self.search.set_query(query.to_string());
        self.search.find_matches(&self.buffer);
        self.search_mode = self.search.match_count() > 0; // 沒有結果就關閉搜尋模式
        if !self.search_mode {
            self.message = Some(format!("No matches found for '{}'", query));
            return;
        }

        let cursor_byte: usize = self
            .buffer
            .get_line_content(self.cursor.row)
            .chars()
            .take(self.cursor.col)
            .map(char::len_utf8)
            .sum();
        if let Some((row, byte_col)) = self.search.select_from(self.cursor.row, cursor_byte) {
            self.jump_to_match(row, byte_col);
            self.message = Some(format!(
                "Found {} matches, at {} (ESC to exit search mode)",
                self.search.match_count(),
                self.search.current_index() + 1
            ));
        }
    }

    fn find_next(&mut self) {
        let found = self.search.next_match();
        self.show_match(found);
    }

    fn find_prev(&mut self) {
        let found = self.search.prev_match();
        self.show_match(found);
    }

    fn show_match(&mut self, found: Option<(usize, usize)>) {
        if let Some((row, byte_col)) = found {
            self.jump_to_match(row, byte_col);
            self.message = Some(format!(
                "Match {}/{} (ESC to exit search mode)",
                self.search.current_index() + 1,
                self.search.match_count()
            ));
        }
    }

    // ── 視圖控制 ──

    fn resize(&mut self) -> Result<()> {
        self.terminal.update_size()?; // 對話框依賴 terminal.size()，必須同步更新
        self.view.update_size();
        self.resync_cursor();
        Ok(())
    }

    /// 切換顯示模式（單行/多行）
    fn toggle_display_mode(&mut self) {
        self.view.toggle_display_mode();
        self.resync_cursor();
        self.message = Some(format!(
            "Display Mode: {}",
            self.view.get_display_mode_name()
        ));
    }

    #[cfg(feature = "syntax-highlighting")]
    fn toggle_syntax_highlight(&mut self) {
        self.highlight_enabled = !self.highlight_enabled;
        self.message = Some(format!(
            "Syntax Highlight: {}",
            if self.highlight_enabled {
                "Enabled"
            } else {
                "Disabled"
            }
        ));
    }

    fn show_help(&mut self) {
        if let Err(e) = crate::dialog::show_help(self.terminal.size()) {
            self.message = Some(format!("Failed to show help: {}", e));
        }
        // 重新繪製編輯器畫面
        self.view.invalidate_cache();
    }

    /// 是否選取了內容（起點等於終點的空選取不算）
    fn has_selection(&self) -> bool {
        self.selection_bounds()
            .is_some_and(|(start, end)| start != end)
    }

    /// 跳躍檔案 1/10 的距離（Ctrl+PageUp/PageDown 及其選取版本共用）
    fn jump_tenth(&mut self, up: bool) {
        let total_lines = self.buffer.line_count();
        let jump_distance = total_lines.max(10) / 10; // 至少跳 1 行
        self.cursor.row = if up {
            self.cursor.row.saturating_sub(jump_distance)
        } else {
            self.cursor
                .row
                .saturating_add(jump_distance)
                .min(total_lines.saturating_sub(1))
        };
        self.cursor
            .set_position(&self.buffer, &self.view, self.cursor.row, self.cursor.col);
    }

    /// 複製選取（或整行）後關閉選擇模式並清除選擇範圍
    /// use_system: true 表示使用系統剪貼簿，false 表示僅使用內部剪貼簿
    fn do_copy(&mut self, use_system: bool) {
        let text = self.get_copy_text();
        self.set_clipboard_text(text, use_system);
        self.selection_mode = false;
        self.selection = None;
    }

    /// 貼上剪貼簿內容；use_system 同 do_copy
    fn do_paste(&mut self, use_system: bool) {
        let text = self.get_clipboard_text(use_system);
        self.paste_text(text);
        self.selection_mode = false; // 貼上後關閉選擇模式
    }

    /// Bracketed Paste 直接貼上文字
    fn paste_bracketed(&mut self, text: String) {
        if self.has_selection() {
            self.delete_selection();
        }
        self.paste_text(text);
        self.selection_mode = false; // 貼上後關閉選擇模式
    }

    /// 剪切：複製選取（或整行）後刪除
    /// use_system: true 表示使用系統剪貼簿，false 表示僅使用內部剪貼簿
    fn do_cut(&mut self, use_system: bool) {
        let text = self.get_copy_text();
        self.set_clipboard_text(text, use_system);

        // 剪切後刪除內容
        if self.has_selection() {
            self.delete_selection();
        } else {
            self.delete_current_line();
        }

        // 剪切後關閉選擇模式
        self.selection_mode = false;
    }

    /// 獲取要複製/剪切的文本
    /// 如果有選擇範圍，返回選擇的文本；否則返回當前整行（帶換行符）
    fn get_copy_text(&mut self) -> String {
        if self.has_selection() {
            self.line_copy = None;
            self.get_selected_text()
        } else {
            // 複製當前整行（完整內容，包括尾部空格和換行符）
            let line_text = self.buffer.get_line_full(self.cursor.row);
            // 確保以換行符結尾（用於識別整行貼上）
            let text = if line_text.ends_with('\n') {
                line_text
            } else {
                format!("{}\n", line_text)
            };
            self.line_copy = Some(text.replace("\r\n", "\n"));
            text
        }
    }

    /// 設置剪貼簿內容
    /// use_system: true 表示使用系統剪貼簿，false 表示僅使用內部剪貼簿
    fn set_clipboard_text(&mut self, text: String, use_system: bool) {
        if use_system {
            // 嘗試系統剪貼簿，失敗則回退到內部剪貼簿
            if self.clipboard.set_text(&text).is_err() {
                self.message = Some("System clipboard unavailable; copied internally".to_string());
            }
            self.internal_clipboard = text; // 同步到內部剪貼簿
        } else {
            // 僅使用內部剪貼簿
            self.internal_clipboard = text;
            self.message = Some("Copied (internal clipboard)".to_string());
        }
    }

    /// 獲取剪貼簿內容
    /// use_system: true 表示優先使用系統剪貼簿，false 表示僅使用內部剪貼簿
    fn get_clipboard_text(&mut self, use_system: bool) -> String {
        if use_system {
            // 嘗試從系統剪貼簿獲取，失敗則使用內部剪貼簿
            self.clipboard.get_text().unwrap_or_else(|_| {
                if self.internal_clipboard.is_empty() {
                    self.message =
                        Some("Nothing to paste (system clipboard unavailable)".to_string());
                    String::new()
                } else {
                    self.internal_clipboard.clone()
                }
            })
        } else {
            // 僅使用內部剪貼簿
            if self.internal_clipboard.is_empty() {
                self.message = Some("Nothing to paste (internal clipboard)".to_string());
                String::new()
            } else {
                self.internal_clipboard.clone()
            }
        }
    }

    /// 執行貼上操作
    fn paste_text(&mut self, text: String) {
        if text.is_empty() {
            return;
        }

        if self.has_selection() {
            self.delete_selection();
        }
        // 統一為 \n 計算游標，插入時轉為檔案的行尾符號
        let text = text.replace("\r\n", "\n");
        let eol = self.buffer.line_ending();
        let insert_text = if eol == "\n" {
            text.clone()
        } else {
            text.replace('\n', eol)
        };

        // 只有貼上 wedi 自己「複製整行」的內容才整行貼上；外部多行文字插入在游標處
        let is_whole_line = self.line_copy.as_deref() == Some(text.as_str());

        if is_whole_line {
            // 整行貼上：在光標所在行的開始處插入
            let line_start = self.buffer.line_to_char(self.cursor.row);
            self.buffer.insert(line_start, &insert_text);
            self.view.invalidate_cache();

            // 計算插入了多少行
            let inserted_lines = text.chars().filter(|&c| c == '\n').count();

            // 光標移動到被擠下去的原行首
            self.cursor.row += inserted_lines;
            self.cursor.reset_to_line_start();
        } else {
            // 普通貼上：在光標位置插入
            let pos = self.cursor.char_position(&self.buffer);
            self.buffer.insert(pos, &insert_text);
            self.view.invalidate_cache();
            // 移動到貼上內容末尾
            for ch in text.chars() {
                if ch == '\n' {
                    self.cursor.row += 1;
                    self.cursor.col = 0;
                } else {
                    self.cursor.col += 1;
                }
            }
            self.resync_cursor();
        }
    }

    /// 版面改變後（換行模式、行號、視窗大小）重新同步游標的視覺行
    fn resync_cursor(&mut self) {
        let (row, col) = (self.cursor.row, self.cursor.col);
        self.cursor.set_position(&self.buffer, &self.view, row, col);
    }

    /// 跳到搜尋匹配：Search 以行內 byte 位置記錄，游標需要字元欄位
    fn jump_to_match(&mut self, row: usize, byte_col: usize) {
        let line = self.buffer.get_line_content(row);
        let col = line
            .char_indices()
            .take_while(|&(i, _)| i < byte_col)
            .count();
        self.cursor.set_position(&self.buffer, &self.view, row, col);
        self.clear_selection();
    }

    /// 將選取範圍設為 start_row..=end_row 的整行
    fn select_whole_lines(&mut self, start_row: usize, end_row: usize) {
        self.selection = Some(Selection {
            start: (start_row, 0),
            end: (end_row, self.line_len(end_row)),
        });
    }

    /// 選取涵蓋的列範圍（含頭尾）
    fn selected_rows(&self) -> Option<(usize, usize)> {
        let sel = self.selection?;
        Some((sel.start.min(sel.end).0, sel.start.max(sel.end).0))
    }

    /// 行的字元數（不含換行符）
    fn line_len(&self, row: usize) -> usize {
        self.buffer
            .get_line_content(row)
            .trim_end_matches(['\n', '\r'])
            .chars()
            .count()
    }

    /// 已排序且夾限在緩衝區範圍內的選取端點
    fn selection_bounds(&self) -> Option<((usize, usize), (usize, usize))> {
        let sel = self.selection?;
        let last_row = self.buffer.line_count().saturating_sub(1);
        let clamp = |(row, col): (usize, usize)| {
            let row = row.min(last_row);
            (row, col.min(self.line_len(row)))
        };
        let (a, b) = (clamp(sel.start), clamp(sel.end));
        Some((a.min(b), a.max(b)))
    }

    fn get_selected_text(&self) -> String {
        if let Some(((start_row, start_col), (end_row, end_col))) = self.selection_bounds() {
            let mut text = String::new();

            for row in start_row..=end_row {
                let line = self.buffer.get_line_content(row);
                let line = line.trim_end_matches(['\n', '\r']);

                if row == start_row && row == end_row {
                    // 單行選擇
                    let chars: Vec<char> = line.chars().collect();
                    text.push_str(
                        &chars[start_col..end_col.min(chars.len())]
                            .iter()
                            .collect::<String>(),
                    );
                } else if row == start_row {
                    // 第一行
                    let chars: Vec<char> = line.chars().collect();
                    text.push_str(&chars[start_col..].iter().collect::<String>());
                    text.push('\n');
                } else if row == end_row {
                    // 最後一行
                    let chars: Vec<char> = line.chars().collect();
                    text.push_str(&chars[..end_col.min(chars.len())].iter().collect::<String>());
                } else {
                    // 中間行
                    text.push_str(line);
                    text.push('\n');
                }
            }

            text
        } else {
            String::new()
        }
    }

    fn delete_selection(&mut self) {
        if let Some(((start_row, start_col), (end_row, end_col))) = self.selection_bounds() {
            let start_pos = self.buffer.line_to_char(start_row) + start_col;
            let end_pos = self.buffer.line_to_char(end_row) + end_col;

            self.buffer.delete_range(start_pos, end_pos);
            self.view.invalidate_cache();

            self.cursor
                .set_position(&self.buffer, &self.view, start_row, start_col);
            self.selection = None;
        }
    }

    fn get_debug_info(&self) -> String {
        let total_lines = self.buffer.line_count();
        let screen_rows = self.view.screen_rows;
        let logical_row = self.cursor.row;
        let logical_col = self.cursor.col;
        let visual_line_index = self.cursor.visual_line_index;

        // 計算可用列寬度
        let available_width = self.view.get_available_width(&self.buffer);

        // 計算當前行的視覺列位置和總字符數
        let (
            visual_col_in_line,
            line_char_count,
            line_visual_width,
            total_visual_lines,
            current_visual_line_width,
        ) = if let Some(line) = self.buffer.line(logical_row) {
            let line_str = line.to_string();
            let line_str = line_str.trim_end_matches(['\n', '\r']);
            let visual_col = self.view.logical_col_to_visual_col(line_str, logical_col);
            let char_count = line_str.chars().count();

            // 計算在當前視覺行內的列位置
            let visual_lines = self
                .view
                .calculate_visual_lines_for_row(&self.buffer, logical_row);
            let total_visual_lines = visual_lines.len();
            let mut accumulated = 0;
            for line in visual_lines
                .iter()
                .take(visual_line_index.min(visual_lines.len()))
            {
                accumulated += visual_width(line);
            }
            let col_in_visual_line = visual_col.saturating_sub(accumulated);

            // 計算整行的視覺寬度
            let line_visual_width = visual_width(line_str);

            // 計算當前視覺行的寬度
            let current_visual_line_width = if visual_line_index < visual_lines.len() {
                visual_width(&visual_lines[visual_line_index])
            } else {
                0
            };

            (
                col_in_visual_line,
                char_count,
                line_visual_width,
                total_visual_lines,
                current_visual_line_width,
            )
        } else {
            (0, 0, 0, 0, 0)
        };

        // 計算選取的邏輯字數和顯示寬度
        let (selection_char_count, selection_visual_width) = if self.selection.is_some() {
            let selected_text = self.get_selected_text();
            let char_count = selected_text.chars().count();
            let visual_width = visual_width(&selected_text);
            (char_count, visual_width)
        } else {
            (0, 0)
        };

        format!(
            "DEBUG | AA:{}x{} LL:L{}/{}:C{}/{}:{} VL:L{}/{}:C{}/{} SC:{}:{}",
            screen_rows,
            available_width,
            logical_row + 1,
            total_lines,
            logical_col,
            line_char_count,
            line_visual_width,
            visual_line_index + 1,
            total_visual_lines,
            visual_col_in_line,
            current_visual_line_width,
            selection_char_count,
            selection_visual_width
        )
    }

    /// 獲取語法高亮後的行：先依緩衝區的修改記錄讓快取失效，再從最近的檢查點解析
    ///
    /// 超過 [`HIGHLIGHT_BUDGET`] 仍未解析到可見區時回傳 `None`；進度會保留，再次呼叫即可接續
    #[cfg(feature = "syntax-highlighting")]
    fn get_highlighted_lines(&mut self) -> Option<std::collections::HashMap<usize, String>> {
        if !self.highlight_enabled {
            return Some(std::collections::HashMap::new());
        }
        let start_row = self.view.offset_row;
        let end_row = start_row + self.view.screen_rows;
        // 單一失效入口：涵蓋輸入、貼上、撤銷、重新載入等所有修改
        if let Some(row) = self.buffer.take_changed_from() {
            self.highlight_cache.invalidate_from(row);
        }
        let Some(ref engine) = self.highlight_engine else {
            return Some(std::collections::HashMap::new());
        };
        let buffer = &self.buffer;
        self.highlight_cache.highlight_rows_within(
            engine,
            buffer.line_count(),
            start_row,
            end_row,
            HIGHLIGHT_BUDGET,
            |row| buffer.line(row).map(|line| line.to_string()),
        )
    }

    /// 分段解析可見行，直到完成（`None`）或有輸入事件
    #[cfg(feature = "syntax-highlighting")]
    fn highlight_until_input(&mut self) -> Result<Option<InputEvent>> {
        loop {
            if let Some(input) = Terminal::poll_input()? {
                return Ok(Some(input));
            }
            if self.get_highlighted_lines().is_some() {
                return Ok(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use wedi_core::keymap::Direction;

    /// 記憶體內的系統剪貼簿；`text` 為 `None` 表示無法使用（如 SSH）
    pub struct ClipboardManager {
        text: std::cell::RefCell<Option<String>>,
    }

    impl ClipboardManager {
        pub fn new() -> Result<Self> {
            Ok(Self {
                text: std::cell::RefCell::new(Some(String::new())),
            })
        }

        pub fn set_text(&self, text: &str) -> Result<()> {
            match self.text.borrow_mut().as_mut() {
                Some(current) => *current = text.to_string(),
                None => anyhow::bail!("unavailable"),
            }
            Ok(())
        }

        pub fn get_text(&self) -> Result<String> {
            self.text
                .borrow()
                .clone()
                .ok_or_else(|| anyhow::anyhow!("unavailable"))
        }
    }

    /// 以固定尺寸的 Terminal 建立無頭編輯器，內容寫入暫存檔
    fn editor_with(dir: &TempDir, name: &str, bytes: &[u8]) -> Editor {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let config = EncodingConfig {
            read_encoding: None,
            save_encoding: None,
        };
        #[cfg(feature = "syntax-highlighting")]
        let editor = Editor::with_terminal(
            Terminal::with_size((80, 24)),
            Some(&path),
            false,
            &config,
            None,
            None,
        );
        #[cfg(not(feature = "syntax-highlighting"))]
        let editor =
            Editor::with_terminal(Terminal::with_size((80, 24)), Some(&path), false, &config);
        editor.unwrap()
    }

    fn run(editor: &mut Editor, commands: Vec<Command>) {
        for command in commands {
            editor.handle_command(command).unwrap();
        }
    }

    fn text(editor: &Editor) -> String {
        (0..editor.buffer.line_count())
            .map(|i| editor.buffer.get_line_content(i))
            .collect()
    }

    #[test]
    fn test_headless_typing() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"bc\n");
        run(&mut editor, vec![Command::Insert('a')]);
        assert_eq!(text(&editor), "abc\n");
        assert_eq!((editor.cursor.row, editor.cursor.col), (0, 1));
    }

    #[test]
    fn test_lossy_file_warns_and_needs_second_save() {
        // 稽核 F5：無效位元組被替換為 U+FFFD，開檔要警告，存檔需再確認一次
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "bad.txt", b"a\xff\n");
        let path = dir.path().join("bad.txt");
        assert!(editor.message.as_deref().unwrap().contains('\u{FFFD}'));
        run(&mut editor, vec![Command::Save]);
        assert_eq!(std::fs::read(&path).unwrap(), b"a\xff\n");
        run(&mut editor, vec![Command::Save]);
        assert_eq!(editor.message.as_deref(), Some("File saved"));
        // 中間夾其他命令則重新要求確認
        let mut editor = editor_with(&dir, "bad2.txt", b"a\xff\n");
        run(
            &mut editor,
            vec![Command::Save, Command::MoveEnd, Command::Save],
        );
        assert_eq!(
            std::fs::read(dir.path().join("bad2.txt")).unwrap(),
            b"a\xff\n"
        );
    }

    #[test]
    fn test_save_warns_when_file_changed_on_disk() {
        // B32：開檔後被其他程式改過，第一次 Ctrl+S 只警告
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"v1\n");
        let path = dir.path().join("a.txt");
        let read = || std::fs::read_to_string(&path).unwrap();

        // 沒有外部修改：連續存檔都不警告
        run(&mut editor, vec![Command::Insert('x'), Command::Save]);
        assert_eq!(editor.message.as_deref(), Some("File saved"));
        run(&mut editor, vec![Command::Insert('y'), Command::Save]);
        assert_eq!(read(), "xyv1\n");

        std::fs::write(&path, "someone else\n").unwrap();
        run(&mut editor, vec![Command::Save]);
        assert!(editor
            .message
            .as_deref()
            .unwrap()
            .contains("changed on disk"));
        assert_eq!(read(), "someone else\n");
        // 中間夾其他命令則重新要求確認
        run(&mut editor, vec![Command::MoveEnd, Command::Save]);
        assert_eq!(read(), "someone else\n");
        run(&mut editor, vec![Command::Save]);
        assert_eq!(read(), "xyv1\n");

        // 確認只對這一次有效：存檔後立刻又被改，仍要再警告
        std::fs::write(&path, "changed again\n").unwrap();
        run(&mut editor, vec![Command::Save]);
        assert_eq!(read(), "changed again\n");

        // 被刪除也算外部修改
        run(&mut editor, vec![Command::Save]);
        std::fs::remove_file(&path).unwrap();
        run(&mut editor, vec![Command::Save]);
        assert!(!path.exists());
    }

    #[test]
    fn test_save_warns_when_new_file_was_created_by_someone_else() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "new.txt", b"");
        let path = dir.path().join("new.txt");
        std::fs::remove_file(&path).unwrap();
        let config = EncodingConfig {
            read_encoding: None,
            save_encoding: None,
        };
        editor.buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
        std::fs::write(&path, "theirs\n").unwrap();
        run(&mut editor, vec![Command::Insert('x'), Command::Save]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs\n");
    }

    #[test]
    fn test_copy_after_unindent_does_not_panic() {
        // 稽核 R1：選取範圍在 Unindent 改寫行後仍保留舊欄位
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "sel.txt", b"    ab\nline2\n");
        run(
            &mut editor,
            vec![
                Command::MoveEnd,
                Command::ExtendSelection(Direction::Down),
                Command::Unindent,
                Command::CopyInternal,
            ],
        );
        assert_eq!(editor.internal_clipboard, "ab\nline2");
    }

    #[test]
    fn test_undo_clears_selection() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "u.txt", b"abcdef\n");
        run(
            &mut editor,
            vec![
                Command::MoveEnd,
                Command::Insert('g'),
                Command::ExtendSelection(Direction::Left),
                Command::Undo,
            ],
        );
        assert!(editor.selection.is_none());
        run(&mut editor, vec![Command::CopyInternal]);
    }

    #[test]
    fn test_find_next_lands_on_char_column() {
        // 稽核 R2：CJK 行上匹配的 byte 位置曾被當成字元欄位
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "s.txt", "中文abc\nxyz\n".as_bytes());
        editor.search.set_query("abc".to_string());
        editor.search.find_matches(&editor.buffer);
        editor.search_mode = true;
        run(&mut editor, vec![Command::FindNext, Command::Insert('X')]);
        assert_eq!(text(&editor), "中文Xabc\nxyz\n");
    }

    #[test]
    fn test_toggle_display_mode_resyncs_visual_line() {
        // 稽核 R6：切換換行模式後 visual_line_index 仍停在舊值
        let dir = TempDir::new().unwrap();
        let long = format!("{}\n", "x".repeat(250));
        let mut editor = editor_with(&dir, "w.txt", long.as_bytes());
        run(&mut editor, vec![Command::MoveEnd]);
        assert!(editor.cursor.visual_line_index > 0);
        run(&mut editor, vec![Command::ToggleDisplayMode]);
        assert!(!editor.view.wrap_mode);
        assert_eq!(editor.cursor.visual_line_index, 0);
    }

    #[test]
    fn test_crlf_join_and_edit_keep_crlf() {
        // 稽核 R3：CRLF 檔案 Backspace/Delete 一次合併；Enter、貼上、註解保留 CRLF
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "c.rs", b"ab\r\ncd\r\n");
        run(&mut editor, vec![Command::MoveDown, Command::Backspace]);
        assert_eq!(text(&editor), "abcd\r\n");
        assert_eq!((editor.cursor.row, editor.cursor.col), (0, 2));
        run(&mut editor, vec![Command::Insert('\n')]);
        assert_eq!(text(&editor), "ab\r\ncd\r\n");
        run(
            &mut editor,
            vec![Command::MoveUp, Command::MoveEnd, Command::Delete],
        );
        assert_eq!(text(&editor), "abcd\r\n");
        run(&mut editor, vec![Command::PasteText("x\ny".to_string())]);
        assert_eq!(text(&editor), "abx\r\nycd\r\n");
        run(&mut editor, vec![Command::ToggleComment]);
        assert_eq!(text(&editor), "abx\r\n// ycd\r\n");
    }

    #[test]
    fn test_comment_toggle_keeps_tabs_and_skips_unknown_types() {
        // 稽核 F12：Tab 縮排被改成空格；F13：未知類型誤用 #
        let dir = TempDir::new().unwrap();
        let src = b"all:\n\tcc -o a a.c\n";
        let mut editor = editor_with(&dir, "Makefile", src);
        run(&mut editor, vec![Command::MoveDown, Command::ToggleComment]);
        assert_eq!(text(&editor), "all:\n\t# cc -o a a.c\n");
        run(&mut editor, vec![Command::ToggleComment]);
        assert_eq!(text(&editor).as_bytes(), src);

        let mut editor = editor_with(&dir, "a.json", b"{}\n");
        run(&mut editor, vec![Command::ToggleComment]);
        assert_eq!(text(&editor), "{}\n");
        assert_eq!(
            editor.message.as_deref(),
            Some("No comment style for this file type")
        );
    }

    #[test]
    fn test_undo_groups_words_and_commands_and_tracks_save_point() {
        // 稽核 F17：每個字元一次撤銷；多行命令需 N–2N 次；回到存檔點不清除 [modified]
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "u.txt", b"a\nb\nc\n");
        let typing: Vec<Command> = "hi yo".chars().map(Command::Insert).collect();
        run(&mut editor, typing);
        assert_eq!(text(&editor), "hi yoa\nb\nc\n");
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), "hi a\nb\nc\n");
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), "a\nb\nc\n");
        assert!(!editor.buffer.is_modified());

        // 三行縮排：一次撤銷
        run(
            &mut editor,
            vec![
                Command::ExtendSelection(Direction::Down),
                Command::ExtendSelection(Direction::Down),
                Command::Indent,
            ],
        );
        assert_ne!(text(&editor), "a\nb\nc\n");
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), "a\nb\nc\n");

        // 存檔後輸入再撤銷：回到存檔點清除 [modified]；重做則再次標記
        run(&mut editor, vec![Command::Insert('x'), Command::Save]);
        assert!(!editor.buffer.is_modified());
        run(&mut editor, vec![Command::Insert('y')]);
        assert!(editor.buffer.is_modified());
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), "xa\nb\nc\n");
        assert!(!editor.buffer.is_modified());
        run(&mut editor, vec![Command::Redo]);
        assert!(editor.buffer.is_modified());
    }

    #[cfg(feature = "syntax-highlighting")]
    #[test]
    fn test_highlight_follows_undo() {
        // 稽核 F17：撤銷後高亮快取也要失效（先前只有部分編輯路徑清除快取）
        let dir = TempDir::new().unwrap();
        let body = "int a = 1;\nint b = 2;\nint c = 3;\n";
        let mut editor = editor_with(&dir, "a.c", body.as_bytes());
        let code = editor.get_highlighted_lines().unwrap();
        run(
            &mut editor,
            vec![Command::Insert('/'), Command::Insert('*')],
        );
        let commented = editor.get_highlighted_lines().unwrap();
        assert_ne!(commented[&2], code[&2]);
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), body);
        assert_eq!(editor.get_highlighted_lines().unwrap(), code);
    }

    #[test]
    fn test_external_paste_ending_in_newline_inserts_at_cursor() {
        // 稽核 F21：以換行結尾的外部貼上不應被當成整行貼上
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"hello world\nsecond\n");
        run(&mut editor, vec![Command::MoveRight; 5]);
        run(
            &mut editor,
            vec![Command::PasteText("AA\nBB\n".to_string())],
        );
        assert_eq!(text(&editor), "helloAA\nBB\n world\nsecond\n");
        assert_eq!((editor.cursor.row, editor.cursor.col), (2, 0));
        // 自己複製的整行仍貼在行首
        let mut editor = editor_with(&dir, "b.txt", b"one\ntwo\n");
        run(&mut editor, vec![Command::CopyInternal, Command::MoveDown]);
        run(
            &mut editor,
            vec![Command::MoveRight, Command::PasteInternal],
        );
        assert_eq!(text(&editor), "one\none\ntwo\n");
    }

    #[test]
    fn test_quit_with_unsaved_changes_needs_two_presses() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"x\n");
        run(&mut editor, vec![Command::Insert('a'), Command::Quit]);
        assert!(!editor.should_quit);
        // 中間夾其他命令就要重新確認
        run(&mut editor, vec![Command::MoveEnd, Command::Quit]);
        assert!(!editor.should_quit);
        run(&mut editor, vec![Command::Quit]);
        assert!(editor.should_quit);
    }

    // ── B28：先前沒有測試的命令 ──

    fn pos(editor: &Editor) -> (usize, usize) {
        (editor.cursor.row, editor.cursor.col)
    }

    /// 選取範圍的（起點, 終點），未排序
    fn sel(editor: &Editor) -> Option<((usize, usize), (usize, usize))> {
        editor.selection.map(|s| (s.start, s.end))
    }

    fn numbered_lines(count: usize) -> String {
        (0..count).map(|i| format!("line {i:03}\n")).collect()
    }

    #[test]
    fn test_copy_cut_paste_use_the_system_clipboard() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"abc\ndef\n");
        run(
            &mut editor,
            vec![
                Command::ExtendSelection(Direction::Right),
                Command::ExtendSelection(Direction::Right),
                Command::Copy,
            ],
        );
        assert_eq!(editor.clipboard.get_text().unwrap(), "ab");
        assert_eq!(editor.internal_clipboard, "ab");
        assert_eq!(sel(&editor), None);

        // 其他程式改了系統剪貼簿：貼上用系統的內容，並取代選取
        editor.clipboard.set_text("XY").unwrap();
        run(
            &mut editor,
            vec![
                Command::MoveHome,
                Command::ExtendSelection(Direction::Right),
                Command::Paste,
            ],
        );
        assert_eq!(text(&editor), "XYbc\ndef\n");
        assert_eq!(pos(&editor), (0, 2));

        // 無選取時剪下整行；貼回時整行插入在行首
        run(&mut editor, vec![Command::MoveDown, Command::Cut]);
        assert_eq!(text(&editor), "XYbc\n");
        assert_eq!(editor.clipboard.get_text().unwrap(), "def\n");
        run(
            &mut editor,
            vec![Command::MoveToFileStart, Command::MoveRight, Command::Paste],
        );
        assert_eq!(text(&editor), "def\nXYbc\n");
        assert_eq!(pos(&editor), (1, 0));

        // 有選取時只剪下選取
        run(
            &mut editor,
            vec![Command::ExtendSelection(Direction::End), Command::Cut],
        );
        assert_eq!(text(&editor), "def\n\n");
        assert_eq!(editor.clipboard.get_text().unwrap(), "XYbc");
    }

    #[test]
    fn test_clipboard_falls_back_to_internal_when_unavailable() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"abc\n");
        *editor.clipboard.text.borrow_mut() = None;
        run(&mut editor, vec![Command::Paste]);
        assert_eq!(text(&editor), "abc\n");
        assert_eq!(
            editor.message.as_deref(),
            Some("Nothing to paste (system clipboard unavailable)")
        );
        run(&mut editor, vec![Command::Copy]);
        assert_eq!(
            editor.message.as_deref(),
            Some("System clipboard unavailable; copied internally")
        );
        run(&mut editor, vec![Command::Paste]);
        assert_eq!(text(&editor), "abc\nabc\n");
    }

    #[test]
    fn test_internal_clipboard_leaves_the_system_one_alone() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"one\ntwo\n");
        editor.clipboard.set_text("system").unwrap();
        run(&mut editor, vec![Command::PasteInternal]);
        assert_eq!(text(&editor), "one\ntwo\n");
        assert_eq!(
            editor.message.as_deref(),
            Some("Nothing to paste (internal clipboard)")
        );
        run(&mut editor, vec![Command::CutInternal]);
        assert_eq!(text(&editor), "two\n");
        run(&mut editor, vec![Command::PasteInternal]);
        assert_eq!(text(&editor), "one\ntwo\n");
        assert_eq!(editor.clipboard.get_text().unwrap(), "system");
    }

    #[test]
    fn test_cursor_motion_commands() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", numbered_lines(100).as_bytes());
        // 100 行 + 結尾換行後的空行（若有）由緩衝區決定
        let last = editor.buffer.line_count() - 1;
        let tenth = editor.buffer.line_count() / 10;
        let last_end = (last, editor.line_len(last));
        let page = editor.view.screen_rows;

        // 每一步都從上一步的位置開始；移動一律清除選取
        for (command, expected) in [
            (Command::MoveRight, (0, 1)),
            (Command::MoveDown, (1, 1)),
            (Command::MoveEnd, (1, 8)),
            (Command::MoveRight, (2, 0)),
            (Command::MoveLeft, (1, 8)),
            (Command::MoveUp, (0, 8)),
            (Command::MoveHome, (0, 0)),
            (Command::MoveUp, (0, 0)),
            (Command::MoveLeft, (0, 0)),
            (Command::PageDown, (page, 0)),
            (Command::PageUp, (0, 0)),
            // 非搜尋模式的 FindNext / FindPrev 等同翻頁
            (Command::FindNext, (page, 0)),
            (Command::FindPrev, (0, 0)),
            (Command::JumpTenthDown, (tenth, 0)),
            (Command::JumpTenthUp, (0, 0)),
            (Command::JumpTenthUp, (0, 0)),
            (Command::MoveToFileEnd, last_end),
            (Command::MoveToFileStart, (0, 0)),
        ] {
            editor.selection = Some(Selection {
                start: (0, 0),
                end: (0, 1),
            });
            let name = format!("{command:?}");
            run(&mut editor, vec![command]);
            assert_eq!(pos(&editor), expected, "{name}");
            assert_eq!(sel(&editor), None, "{name}");
        }
    }

    /// 捲動後，斷言光標的視覺行在畫面內，且回報的位置就是它實際繪製的那一列
    fn assert_cursor_on_screen(editor: &mut Editor, context: &str) {
        let Editor {
            view,
            buffer,
            cursor,
            ..
        } = editor;
        view.scroll_if_needed(cursor, buffer, false);
        // 不用快取重算每一行的高度
        let width = view.get_available_width(buffer);
        let rows_before = |row: usize| -> usize {
            (0..row)
                .map(|r| {
                    let layout = wedi_core::view::LineLayout::new(buffer, r, width, view.wrap_mode);
                    layout.map_or(1, |l| l.visual_height)
                })
                .sum()
        };
        let top = rows_before(view.offset_row) + view.offset_visual;
        assert!(top < rows_before(view.offset_row + 1), "{context}: 頂端");
        let here = rows_before(cursor.row) + cursor.visual_line_index;
        let y = view.get_cursor_visual_position(cursor, buffer).1;
        assert_eq!(here.checked_sub(top), Some(y), "{context}: 游標列");
        // 游標下方保留一列（畫面夠高時）
        assert!(y <= view.screen_rows.saturating_sub(2), "{context}: y={y}");
    }

    #[test]
    fn test_line_taller_than_screen_scrolls_with_cursor() {
        // B38：長過一個畫面的行，後半段看不到也無法確認輸入
        let dir = TempDir::new().unwrap();
        let tall = "0123 ".repeat(800); // 80 欄下約 53 個視覺行
        let content = format!("a\n{tall}\nnext\n");
        let mut editor = editor_with(&dir, "a.txt", content.as_bytes());
        let page = editor.view.screen_rows;

        run(&mut editor, vec![Command::MoveDown, Command::MoveEnd]);
        assert_cursor_on_screen(&mut editor, "End");
        run(&mut editor, vec![Command::Insert('X')]);
        assert_cursor_on_screen(&mut editor, "輸入");
        run(&mut editor, vec![Command::MoveHome]);
        assert_cursor_on_screen(&mut editor, "Home");
        assert_eq!((editor.view.offset_row, editor.view.offset_visual), (1, 0));

        // 一次一列往下走到下一行：頂端每次最多移動一個視覺行，不會跳過整段
        let mut steps = 0;
        while editor.cursor.row == 1 {
            let before = (editor.view.offset_row, editor.view.offset_visual);
            run(&mut editor, vec![Command::MoveDown]);
            assert_cursor_on_screen(&mut editor, "Down");
            let after = (editor.view.offset_row, editor.view.offset_visual);
            assert!(after == before || after == (before.0, before.1 + 1));
            steps += 1;
        }
        assert!(steps > page);
        assert_eq!(editor.view.offset_row, 1, "下一行出現時仍看得到長行結尾");
        while editor.cursor.row > 0 {
            run(&mut editor, vec![Command::MoveUp]);
            assert_cursor_on_screen(&mut editor, "Up");
        }

        // 行變短、視窗變矮、切換單行模式後，頂端位置仍有效
        run(&mut editor, vec![Command::MoveDown, Command::MoveEnd]);
        assert_cursor_on_screen(&mut editor, "End");
        editor.view.resize(5, 40);
        editor.resync_cursor();
        assert_cursor_on_screen(&mut editor, "縮小");
        run(&mut editor, vec![Command::ToggleDisplayMode]);
        assert_cursor_on_screen(&mut editor, "單行模式");
        assert_eq!(editor.view.offset_visual, 0);
        run(&mut editor, vec![Command::ToggleDisplayMode]);
        assert_cursor_on_screen(&mut editor, "多行模式");
        editor.selection = Some(Selection {
            start: (1, 3),
            end: (1, 4000),
        });
        run(&mut editor, vec![Command::Delete]);
        assert_cursor_on_screen(&mut editor, "刪短");
    }

    #[test]
    fn test_page_keys_move_by_screen_rows() {
        // B38：翻頁以視覺行計，不會一次跳過長過畫面的行
        let dir = TempDir::new().unwrap();
        let content = format!("{}\nnext\n", "0123 ".repeat(800));
        let mut editor = editor_with(&dir, "a.txt", content.as_bytes());
        let page = editor.view.screen_rows;
        run(&mut editor, vec![Command::PageDown]);
        let at = |e: &Editor| (e.cursor.row, e.cursor.visual_line_index);
        assert_eq!(at(&editor), (0, page));
        run(&mut editor, vec![Command::PageDown]);
        assert_eq!(at(&editor), (0, 2 * page));
        run(&mut editor, vec![Command::PageUp]);
        assert_eq!(at(&editor), (0, page));
        run(&mut editor, vec![Command::PageUp, Command::PageUp]);
        assert_eq!(at(&editor), (0, 0));

        // 最後一行也長過畫面時，停在它的最後一個視覺行
        let mut editor = editor_with(&dir, "b.txt", "0123 ".repeat(800).as_bytes());
        run(&mut editor, vec![Command::MoveToFileEnd]);
        let end = at(&editor);
        run(&mut editor, vec![Command::MoveToFileStart]);
        run(&mut editor, (0..9).map(|_| Command::PageDown).collect());
        assert_eq!(at(&editor), end);
    }

    #[test]
    fn test_far_jump_into_wrapped_lines_shows_target() {
        // B38：跳過 3 個畫面以上時，目標上方的折行曾把它擠出畫面一幀
        let dir = TempDir::new().unwrap();
        let content = format!("{}\n", "x".repeat(395)).repeat(200);
        let mut editor = editor_with(&dir, "a.txt", content.as_bytes());
        for row in [100, 199, 10, 90, 0] {
            let (buffer, view) = (&editor.buffer, &editor.view);
            editor.cursor.move_to_line(buffer, view, row);
            assert_cursor_on_screen(&mut editor, &format!("第 {row} 行"));
        }
    }

    #[test]
    fn test_cursor_stays_on_screen_in_random_session() {
        let dir = TempDir::new().unwrap();
        for seed in 1..=4u64 {
            let mut state = seed;
            let mut next = |n: usize| {
                // LCG：可重現，不需要額外的套件
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695);
                (state >> 33) as usize % n
            };
            let mut content = String::new();
            for _ in 0..30 {
                let unit = ["ab ", "中文字", "\tx", "é😀"][next(4)];
                content.push_str(&unit.repeat([0, 3, 60, 400][next(4)]));
                content.push('\n');
            }
            let mut editor = editor_with(&dir, "r.txt", content.as_bytes());
            for step in 0..200 {
                let command = match next(24) {
                    0..=2 => Command::MoveUp,
                    3..=5 => Command::MoveDown,
                    6 => Command::MoveLeft,
                    7 => Command::MoveRight,
                    8 => Command::MoveHome,
                    9 | 10 => Command::MoveEnd,
                    11 | 12 => Command::PageUp,
                    13 | 14 => Command::PageDown,
                    15 => Command::JumpTenthUp,
                    16 => Command::JumpTenthDown,
                    17 => Command::MoveToFileEnd,
                    18 => Command::Insert('中'),
                    19 => Command::Insert('\n'),
                    20 => Command::Backspace,
                    21 => Command::Undo,
                    22 => Command::ToggleDisplayMode,
                    _ => {
                        editor.view.resize(1 + next(30), 12 + next(90));
                        editor.resync_cursor();
                        Command::MoveDown
                    }
                };
                let context = format!("seed {seed} step {step} {command:?}");
                run(&mut editor, vec![command]);
                assert_cursor_on_screen(&mut editor, &context);
            }
        }
    }

    #[test]
    fn test_extend_selection_in_every_direction() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", numbered_lines(100).as_bytes());
        let last = editor.buffer.line_count() - 1;
        let tenth = editor.buffer.line_count() / 10;
        let last_end = (last, editor.line_len(last));
        let page = editor.view.screen_rows;
        let start = (50, 3);

        for (direction, end) in [
            (Direction::Up, (49, 3)),
            (Direction::Down, (51, 3)),
            (Direction::Left, (50, 2)),
            (Direction::Right, (50, 4)),
            (Direction::Home, (50, 0)),
            (Direction::End, (50, 8)),
            (Direction::FileStart, (0, 0)),
            (Direction::FileEnd, last_end),
            (Direction::PageUp, (50 - page, 3)),
            (Direction::PageDown, (50 + page, 3)),
            (Direction::TenthUp, (50 - tenth, 3)),
            (Direction::TenthDown, (50 + tenth, 3)),
        ] {
            editor.selection = None;
            editor
                .cursor
                .set_position(&editor.buffer, &editor.view, start.0, start.1);
            run(&mut editor, vec![Command::ExtendSelection(direction)]);
            assert_eq!(sel(&editor), Some((start, end)), "{direction:?}");
            assert_eq!(pos(&editor), end, "{direction:?}");
        }
    }

    #[test]
    fn test_select_all_and_selection_mode() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"ab\ncde");
        run(&mut editor, vec![Command::SelectAll]);
        assert_eq!(sel(&editor), Some(((0, 0), (1, 3))));
        assert_eq!(pos(&editor), (1, 3));
        assert_eq!(editor.get_selected_text(), "ab\ncde");

        // 開啟選擇模式時建立空選取；ESC 一次剝一層：訊息 → 選取 → 搜尋模式
        run(
            &mut editor,
            vec![Command::MoveHome, Command::ToggleSelectionMode],
        );
        assert!(editor.selection_mode);
        assert_eq!(sel(&editor), Some(((1, 0), (1, 0))));
        editor.search_mode = true;
        run(&mut editor, vec![Command::ClearMessage]);
        assert_eq!(editor.message, None);
        assert!(editor.selection_mode && editor.search_mode);
        run(&mut editor, vec![Command::ClearMessage]);
        assert_eq!(sel(&editor), None);
        assert!(!editor.selection_mode && editor.search_mode);
        run(&mut editor, vec![Command::ClearMessage]);
        assert!(!editor.search_mode);
    }

    #[test]
    fn test_cut_and_delete_line_leave_the_same_state() {
        let dir = TempDir::new().unwrap();
        for (content, row, want, want_row) in [
            ("a\nb\nc", 1, "a\nc", 1),
            ("a\nb\nc\n", 0, "b\nc\n", 0),
            ("a\nb\n", 2, "a\nb\n", 1),
            ("abc", 0, "", 0),
            ("", 0, "", 0),
        ] {
            for command in [Command::CutInternal, Command::DeleteLine] {
                let mut editor = editor_with(&dir, "a.txt", content.as_bytes());
                let mut commands = vec![Command::MoveDown; row];
                commands.extend([Command::MoveEnd, command.clone()]);
                run(&mut editor, commands);
                assert_eq!(text(&editor), want, "{content:?} {command:?}");
                assert_eq!(pos(&editor), (want_row, 0), "{content:?} {command:?}");
            }
        }
    }

    #[test]
    fn test_delete_line_and_selected_text() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"a\nb\nc\nd");
        run(&mut editor, vec![Command::MoveDown, Command::DeleteLine]);
        assert_eq!(text(&editor), "a\nc\nd");
        assert_eq!(pos(&editor), (1, 0));
        run(
            &mut editor,
            vec![Command::MoveToFileEnd, Command::DeleteLine],
        );
        assert_eq!(pos(&editor), (1, 0));
        assert!(!text(&editor).contains('d'));

        // 選取碰到的每一行都刪除
        let mut editor = editor_with(&dir, "b.txt", b"a\nb\nc\n");
        run(
            &mut editor,
            vec![
                Command::ExtendSelection(Direction::Down),
                Command::DeleteLine,
            ],
        );
        assert_eq!(text(&editor), "c\n");
        assert_eq!(sel(&editor), None);

        // Insert / Backspace / Delete 遇到選取時取代或刪除選取
        for (command, expected) in [
            (Command::Insert('X'), "Xc\n"),
            (Command::Backspace, "c\n"),
            (Command::Delete, "c\n"),
            (Command::PasteText("PQ".to_string()), "PQc\n"),
        ] {
            let mut editor = editor_with(&dir, "c.txt", b"abc\n");
            run(
                &mut editor,
                vec![
                    Command::ExtendSelection(Direction::Right),
                    Command::ExtendSelection(Direction::Right),
                    command,
                ],
            );
            assert_eq!(text(&editor), expected);
            assert_eq!(sel(&editor), None);
        }
    }

    #[test]
    fn test_block_comment_and_single_line_indent() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.rs", b"a\n// b\n");
        let both = || Command::ExtendSelection(Direction::Down);
        // 有任一行未註解：全部加上；已註解的行不重複加
        run(&mut editor, vec![both(), Command::ToggleComment]);
        assert_eq!(text(&editor), "// a\n// b\n");
        assert_eq!(editor.message.as_deref(), Some("Added comments"));
        assert_eq!(sel(&editor), Some(((0, 0), (1, 4))));
        run(&mut editor, vec![Command::ToggleComment]);
        assert_eq!(text(&editor), "a\nb\n");
        assert_eq!(editor.message.as_deref(), Some("Removed comments"));

        // 單行縮排在游標處插入；退位只刪游標前的空格
        run(
            &mut editor,
            vec![Command::MoveToFileStart, Command::MoveEnd, Command::Indent],
        );
        assert_eq!(text(&editor), "a    \nb\n");
        assert_eq!(pos(&editor), (0, 5));
        run(&mut editor, vec![Command::MoveLeft, Command::Unindent]);
        assert_eq!(text(&editor), "a \nb\n");
        assert_eq!(pos(&editor), (0, 1));
    }

    #[test]
    fn test_search_navigation_wraps_and_ends_on_edit() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"x\nx\nx\n");
        editor.search.set_query("x".to_string());
        editor.search.find_matches(&editor.buffer);
        editor.search_mode = true;
        run(&mut editor, vec![Command::FindPrev]);
        assert_eq!(pos(&editor), (2, 0));
        assert_eq!(
            editor.message.as_deref(),
            Some("Match 3/3 (ESC to exit search mode)")
        );
        run(&mut editor, vec![Command::FindNext]);
        assert_eq!(pos(&editor), (0, 0));
        run(&mut editor, vec![Command::Insert('y')]);
        assert!(!editor.search_mode);
    }

    #[test]
    fn test_undo_and_redo_with_nothing_to_do() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"x\n");
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(editor.message.as_deref(), Some("Nothing to undo"));
        run(&mut editor, vec![Command::Redo]);
        assert_eq!(editor.message.as_deref(), Some("Nothing to redo"));
    }

    #[test]
    fn test_view_toggles_and_resize() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.rs", b"let x = 1;\n");
        let shown = editor.view.show_line_numbers;
        run(&mut editor, vec![Command::ToggleLineNumbers]);
        assert_eq!(editor.view.show_line_numbers, !shown);

        #[cfg(feature = "syntax-highlighting")]
        {
            assert!(editor.highlight_enabled);
            run(&mut editor, vec![Command::ToggleSyntaxHighlight]);
            assert!(!editor.highlight_enabled);
            assert_eq!(
                editor.message.as_deref(),
                Some("Syntax Highlight: Disabled")
            );
            run(&mut editor, vec![Command::ToggleSyntaxHighlight]);
            assert!(editor.highlight_enabled);
        }

        // 沒有終端機時（如 CI）查不到尺寸，命令回報錯誤且不改變畫面
        let before = (editor.view.screen_cols, editor.view.screen_rows);
        let resized = editor.handle_command(Command::Resize);
        match crossterm::terminal::size() {
            Ok((cols, rows)) => {
                resized.unwrap();
                assert_eq!(editor.terminal.size(), (cols, rows));
                assert_eq!(editor.view.screen_cols, cols as usize);
                assert_eq!(editor.view.screen_rows, rows.saturating_sub(1) as usize);
            }
            Err(_) => {
                assert!(resized.is_err());
                assert_eq!((editor.view.screen_cols, editor.view.screen_rows), before);
            }
        }
    }

    #[test]
    fn test_go_to_line() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"a\nb\nc");
        for (input, row, message) in [
            (" 3 ", 2, "Jumped to line 3"),
            ("0", 2, "Invalid line number: 0"),
            ("4", 2, "Invalid line number: 4"),
            ("x", 2, "Please enter a valid number"),
            ("1", 0, "Jumped to line 1"),
        ] {
            editor.go_to_line(input);
            assert_eq!(pos(&editor), (row, 0), "{input}");
            assert_eq!(editor.message.as_deref(), Some(message));
        }
    }

    #[test]
    fn test_jumps_end_the_selection() {
        // B37：跳轉後選取若還在，下一個按鍵會刪掉遠處的文字
        let dir = TempDir::new().unwrap();
        let jumps: [fn(&mut Editor); 4] = [
            |e| e.go_to_line("3"),
            |e| e.find("three"),
            |e| e.find_next(),
            |e| e.find_prev(),
        ];
        for (i, jump) in jumps.into_iter().enumerate() {
            let mut editor = editor_with(&dir, "a.txt", b"one\ntwo\nthree\n");
            editor.find("three");
            run(
                &mut editor,
                vec![
                    Command::MoveToFileStart,
                    Command::ToggleSelectionMode,
                    Command::ExtendSelection(Direction::End),
                ],
            );
            jump(&mut editor);
            assert_eq!(sel(&editor), None, "jump {i}");
            assert!(!editor.selection_mode, "jump {i}");
            run(&mut editor, vec![Command::Insert('Z')]);
            assert_eq!(text(&editor), "one\ntwo\nZthree\n", "jump {i}");
        }

        // 沒有跳轉就維持原狀
        let mut editor = editor_with(&dir, "a.txt", b"one\ntwo\nthree\n");
        run(
            &mut editor,
            vec![
                Command::ToggleSelectionMode,
                Command::ExtendSelection(Direction::End),
            ],
        );
        for input in ["0", "99", "x"] {
            editor.go_to_line(input);
        }
        editor.find("nope");
        assert_eq!(sel(&editor), Some(((0, 0), (0, 3))));
        assert!(editor.selection_mode);
    }

    #[test]
    fn test_reload_clears_selection_and_search_mode() {
        // B42：重新載入後，舊的選取與匹配位置可能已不存在
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"foo\nfoo\nfoo\n");
        editor.find("foo");
        run(
            &mut editor,
            vec![
                Command::ToggleSelectionMode,
                Command::ExtendSelection(Direction::FileEnd),
            ],
        );
        std::fs::write(dir.path().join("a.txt"), b"short\n").unwrap();
        editor.apply_encoding(encoding_rs::UTF_8);
        assert_eq!(sel(&editor), None);
        assert!(!editor.selection_mode && !editor.search_mode);
        assert_eq!(editor.search.get_query(), "foo");
        run(&mut editor, vec![Command::FindPrev, Command::Insert('Q')]);
        assert_eq!(text(&editor), "Qshort\n");
    }

    #[test]
    fn test_empty_selection_acts_like_none() {
        // B45：Alt+S 後還沒移動游標時，複製曾清空剪貼簿
        let dir = TempDir::new().unwrap();
        let start = vec![Command::MoveRight, Command::ToggleSelectionMode];

        let mut editor = editor_with(&dir, "a.rs", b"abc\ndef\n");
        run(&mut editor, start.clone());
        run(&mut editor, vec![Command::CopyInternal]);
        assert_eq!(editor.internal_clipboard, "abc\n");

        // 每個編輯命令的結果都與沒有選取時相同，之後的選取從新位置開始
        for command in [
            Command::Insert('Z'),
            Command::PasteText("XY".to_string()),
            Command::PasteInternal,
            Command::Backspace,
            Command::Delete,
            Command::DeleteLine,
            Command::CutInternal,
            Command::Indent,
            Command::Unindent,
            Command::ToggleComment,
        ] {
            let name = format!("{command:?}");
            let mut plain = editor_with(&dir, "a.rs", b"abc\ndef\n");
            plain.internal_clipboard = "P".to_string();
            run(&mut plain, vec![Command::MoveRight, command.clone()]);

            let mut editor = editor_with(&dir, "a.rs", b"abc\ndef\n");
            editor.internal_clipboard = "P".to_string();
            run(&mut editor, start.clone());
            run(&mut editor, vec![command]);
            assert_eq!(text(&editor), text(&plain), "{name}");
            assert_eq!(pos(&editor), pos(&plain), "{name}");
            assert_eq!(
                editor.internal_clipboard, plain.internal_clipboard,
                "{name}"
            );

            let anchor = pos(&editor);
            run(
                &mut editor,
                vec![Command::ExtendSelection(Direction::Right)],
            );
            assert_eq!(sel(&editor).unwrap().0, anchor, "{name}");
        }
    }

    #[test]
    fn test_commands_that_move_the_cursor_update_its_visual_line() {
        // B33：這些命令曾直接改 row/col，留下舊的 visual_line_index
        type Step = fn(&mut Editor);
        let long = "a".repeat(250);
        let spaces = " ".repeat(250);
        let select_two_rows = |e: &mut Editor| {
            e.selection = Some(Selection {
                start: (0, 0),
                end: (1, 1),
            });
        };
        let cases: [(&str, String, Option<usize>, Step); 13] = [
            ("go to line", format!("{long}\nb\n"), None, |e| {
                e.go_to_line("2")
            }),
            ("cut line", format!("{long}\nb\n"), None, |e| {
                e.do_cut(false)
            }),
            ("cut last line", format!("b\n{long}"), None, |e| {
                e.go_to_line("2");
                run(e, vec![Command::MoveEnd]);
                e.do_cut(false);
            }),
            ("paste line", format!("{long}\nb\n"), None, |e| {
                e.line_copy = Some("x\n".to_string());
                e.paste_text("x\n".to_string());
            }),
            ("paste text", format!("{long}\nb\n"), Some(0), |e| {
                e.paste_text("x".repeat(200))
            }),
            ("paste lines", format!("{long}\nb\n"), None, |e| {
                e.paste_text("x\ny".to_string())
            }),
            ("select all", format!("b\n{long}"), Some(0), |e| {
                run(e, vec![Command::SelectAll])
            }),
            ("indent", format!("{long}\nb\n"), Some(78), |e| {
                run(e, vec![Command::Indent])
            }),
            ("unindent", format!("{spaces}\nb\n"), Some(82), |e| {
                run(e, vec![Command::Unindent])
            }),
            ("indent rows", format!("{long}\nb\n"), None, |e| {
                run(e, vec![Command::Indent])
            }),
            ("unindent rows", format!("  {long}\n  b\n"), None, |e| {
                run(e, vec![Command::Unindent])
            }),
            ("comment rows", format!("{long}\nb\n"), None, |e| {
                run(e, vec![Command::ToggleComment])
            }),
            (
                "uncomment",
                format!("// {}\nb\n", "a".repeat(78)),
                None,
                |e| run(e, vec![Command::ToggleComment]),
            ),
        ];
        let dir = TempDir::new().unwrap();
        let mut failed = Vec::new();
        for (name, content, col, step) in cases {
            let mut editor = editor_with(&dir, "a.rs", content.as_bytes());
            let col = col.unwrap_or_else(|| editor.line_len(0));
            editor
                .cursor
                .set_position(&editor.buffer, &editor.view, 0, col);
            if name.ends_with(" rows") {
                select_two_rows(&mut editor);
            }
            step(&mut editor);

            let (row, col) = pos(&editor);
            let mut expected = editor.cursor;
            expected.set_position(&editor.buffer, &editor.view, row, col);
            let state = |c: &Cursor| (c.visual_line_index, c.desired_visual_col);
            if col > editor.line_len(row) || state(&editor.cursor) != state(&expected) {
                failed.push(name);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    #[test]
    fn test_find_starts_at_the_cursor() {
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", "中x\nx 中x\n".as_bytes());
        run(&mut editor, vec![Command::MoveDown, Command::MoveRight]);
        editor.find("x");
        assert_eq!(pos(&editor), (1, 3));
        assert_eq!(
            editor.message.as_deref(),
            Some("Found 3 matches, at 3 (ESC to exit search mode)")
        );
        // 游標之後沒有匹配：回到檔首
        run(&mut editor, vec![Command::MoveEnd]);
        editor.find("x");
        assert_eq!(pos(&editor), (0, 1));
        assert!(editor.search_mode);

        // 空查詢不改變任何狀態；找不到則離開搜尋模式且不移動
        editor.find("");
        assert!(editor.search_mode);
        editor.find("nope");
        assert!(!editor.search_mode);
        assert_eq!(pos(&editor), (0, 1));
        assert_eq!(
            editor.message.as_deref(),
            Some("No matches found for 'nope'")
        );
    }

    #[test]
    fn test_form_feed_stays_inside_the_line() {
        // B43：End 後輸入曾落到下一行，複製多行曾多出換行
        for sep in ['\u{c}', '\u{2028}'] {
            let dir = TempDir::new().unwrap();
            let content = format!("one{sep}two\nthree\n");
            let mut editor = editor_with(&dir, "a.txt", content.as_bytes());
            editor.select_whole_lines(0, 1);
            assert_eq!(editor.get_selected_text(), format!("one{sep}two\nthree"));
            editor.clear_selection();
            run(&mut editor, vec![Command::MoveEnd, Command::Insert('X')]);
            assert_eq!(text(&editor), format!("one{sep}twoX\nthree\n"));
            assert_eq!(pos(&editor), (0, 8));
        }
    }

    #[test]
    fn test_apply_encoding_reopens_with_that_encoding() {
        // B39：合法 UTF-8 的內容曾忽略 Ctrl+E 的編碼，存檔卻仍用它
        let dir = TempDir::new().unwrap();
        let mut editor = editor_with(&dir, "a.txt", b"h\0i\0\n\0");
        editor.apply_encoding(encoding_rs::UTF_16LE);
        assert_eq!(text(&editor), "hi\n");
        assert_eq!(editor.buffer.save_encoding(), encoding_rs::UTF_16LE);
        // 有 BOM 時以 BOM 為準，並告知使用者
        let mut editor = editor_with(&dir, "b.txt", b"\xff\xfe\x2d\x4e\n\0");
        editor.apply_encoding(encoding_rs::GBK);
        assert_eq!(text(&editor), "中\n");
        assert_eq!(editor.buffer.save_encoding(), encoding_rs::UTF_16LE);
        assert_eq!(
            editor.message.as_deref(),
            Some("File has a UTF-16LE byte-order mark; GBK not used (file reloaded)")
        );
    }

    #[test]
    fn test_apply_encoding() {
        let dir = TempDir::new().unwrap();
        // Big5 的「中文」以 UTF-8 開啟；改編碼後重新載入，未保存的修改被丟棄
        let config = EncodingConfig {
            read_encoding: Some(encoding_rs::UTF_8),
            save_encoding: None,
        };
        let mut editor = editor_with(&dir, "a.txt", b"");
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"\xa4\xa4\xa4\xe5\n").unwrap();
        editor.buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
        run(&mut editor, vec![Command::Insert('z')]);
        editor.apply_encoding(encoding_rs::BIG5);
        assert_eq!(text(&editor), "中文\n");
        assert_eq!(pos(&editor), (0, 0));
        assert!(!editor.buffer.is_modified());
        assert_eq!(
            editor.message.as_deref(),
            Some("Encoding changed to Big5 (file reloaded)")
        );
        // 新編碼解不開：警告
        editor.apply_encoding(encoding_rs::UTF_8);
        assert!(editor.message.as_deref().unwrap().contains('\u{FFFD}'));
        // 讀不到檔案（路徑變成目錄）：回報錯誤並保留內容
        let before = text(&editor);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        editor.apply_encoding(encoding_rs::BIG5);
        assert!(editor
            .message
            .as_deref()
            .unwrap()
            .starts_with("Failed to reload file"));
        assert_eq!(text(&editor), before);

        // 檔案已從磁碟消失：回報錯誤，內容與復原歷史都保留（B34）
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, b"abc\n").unwrap();
        editor.apply_encoding(encoding_rs::UTF_8);
        run(&mut editor, vec![Command::Insert('z')]);
        std::fs::remove_file(&path).unwrap();
        editor.apply_encoding(encoding_rs::BIG5);
        assert_eq!(
            editor.message.as_deref(),
            Some("Failed to reload file: File no longer exists on disk")
        );
        assert_eq!(text(&editor), "zabc\n");
        assert_eq!(editor.buffer.save_encoding(), encoding_rs::UTF_8);
        run(&mut editor, vec![Command::Undo]);
        assert_eq!(text(&editor), "abc\n");

        // 從未存檔的新檔：只設定編碼，保留已輸入的文字；存檔後再消失則視為遺失
        let new_path = dir.path().join("new.txt");
        editor.buffer = RopeBuffer::from_file_with_encoding(&new_path, &config).unwrap();
        run(&mut editor, vec![Command::Insert('中')]);
        editor.apply_encoding(encoding_rs::BIG5);
        assert_eq!(
            editor.message.as_deref(),
            Some("Encoding set to Big5 (will be used on save)")
        );
        assert_eq!(text(&editor), "中");
        run(&mut editor, vec![Command::Save]);
        assert_eq!(std::fs::read(&new_path).unwrap(), b"\xa4\xa4");
        std::fs::remove_file(&new_path).unwrap();
        editor.apply_encoding(encoding_rs::UTF_8);
        assert_eq!(text(&editor), "中");
        assert!(editor
            .message
            .as_deref()
            .unwrap()
            .ends_with("no longer exists on disk"));

        // 沒有檔案路徑：只設定編碼
        editor.buffer = RopeBuffer::new();
        editor.apply_encoding(encoding_rs::BIG5);
        assert_eq!(
            editor.message.as_deref(),
            Some("Encoding set to Big5 (will be used on save)")
        );
    }
}
