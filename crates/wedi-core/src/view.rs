use crate::buffer::RopeBuffer;
use crate::cursor::Cursor;
use crate::terminal::Terminal;
#[cfg(feature = "syntax-highlighting")]
use crate::utils::slice_ansi_text;
use crate::utils::{display_width, push_visible, visible_text, visual_width};
use anyhow::Result;
use crossterm::{
    cursor, queue,
    style::{self, Attribute, Color},
};
use std::io::{self, Write};

// 視圖配置常量
pub(crate) const TAB_WIDTH: usize = 4; // Tab 寬度（空格數）
const CACHE_MULTIPLIER: usize = 3; // 緩存大小倍數（螢幕行數 × 倍數）
const HORIZONTAL_SCROLL_MARGIN: usize = 5; // 水平滾動邊界預留

#[derive(Clone, Debug)]
pub struct LineLayout {
    /// 視覺行（已處理 Tab 並依螢幕寬度換行）
    pub visual_lines: Vec<String>,
    /// 視覺行高度（visual_lines.len()）
    pub visual_height: usize,
    /// logical_col -> visual_col（整行累計視覺座標）
    pub logical_to_visual: Vec<usize>,
}

impl LineLayout {
    pub fn new(
        buffer: &RopeBuffer,
        row: usize,
        available_width: usize,
        wrap: bool,
    ) -> Option<Self> {
        let line = buffer.line(row)?;
        let mut line_str = line.to_string();
        // 去掉結尾換行符
        while matches!(line_str.chars().last(), Some('\n' | '\r')) {
            line_str.pop();
        }

        let (displayed_line, logical_to_visual) = expand_tabs_and_build_map(&line_str);
        let visual_lines = if wrap {
            wrap_line(&displayed_line, available_width)
        } else {
            vec![displayed_line] // 單行模式：不切分
        };
        let visual_height = visual_lines.len();

        Some(LineLayout {
            visual_lines,
            visual_height,
            logical_to_visual,
        })
    }
}

fn expand_tabs_and_build_map(line: &str) -> (String, Vec<usize>) {
    let mut displayed = String::new();
    let mut logical_to_visual = Vec::new();
    let mut visual_col = 0;

    for ch in line.chars() {
        // 記錄「這個 logical_col 對應的視覺座標」
        logical_to_visual.push(visual_col);

        push_visible(&mut displayed, ch);
        visual_col += display_width(ch);
    }

    // 尾端一個 mapping，讓「行尾」也有對應視覺座標
    logical_to_visual.push(visual_col);

    (displayed, logical_to_visual)
}

#[derive(Debug, Clone, Copy)]
pub struct Selection {
    pub start: (usize, usize), // (row, col)
    pub end: (usize, usize),   // (row, col)
}

/// 搜尋高亮資訊：匹配位置為 (行, 行內 byte 起點)，必須依行排序（`Search` 即如此產生）
#[derive(Debug, Clone, Copy)]
pub struct SearchHighlight<'a> {
    pub matches: &'a [(usize, usize)],
    pub query_len: usize, // 查詢字串的 byte 長度
    pub current: usize,   // matches 中當前匹配的索引
}

/// 將行內 byte 位置轉換為視覺列（Tab 展開為 TAB_WIDTH，CJK 計雙寬）
fn byte_col_to_visual_col(line: &str, byte_col: usize) -> usize {
    let mut visual_col = 0;
    for (idx, ch) in line.char_indices() {
        if idx >= byte_col {
            break;
        }
        visual_col += display_width(ch);
    }
    visual_col
}

/// 該邏輯行上的搜尋匹配：(視覺列起點, 終點, 是否為當前匹配)
fn row_matches(
    buffer: &RopeBuffer,
    row: usize,
    search: &SearchHighlight,
) -> Vec<(usize, usize, bool)> {
    // matches 依行排序：二分搜尋該行的區間，不必每行掃描全部匹配
    let first = search.matches.partition_point(|&(r, _)| r < row);
    let count = search.matches[first..].partition_point(|&(r, _)| r == row);
    if count == 0 {
        return Vec::new();
    }
    let line = buffer.line(row).map(|l| l.to_string()).unwrap_or_default();
    let line = line.trim_end_matches(['\n', '\r']);
    (first..first + count)
        .map(|i| {
            let byte_col = search.matches[i].1;
            let start = byte_col_to_visual_col(line, byte_col);
            let end = byte_col_to_visual_col(line, byte_col + search.query_len);
            (start, end, i == search.current)
        })
        .collect()
}

/// 截取可見文字（處理中文寬度，用於單行模式）
fn slice_visible_text(text: &str, start_col: usize, width: usize) -> String {
    let mut result = String::new();
    let mut current_col = 0;

    for ch in text.chars() {
        let ch_width = display_width(ch);

        // 跳過 offset 之前的字符
        if current_col + ch_width <= start_col {
            current_col += ch_width;
            continue;
        }

        // 超出可見範圍則停止
        if current_col >= start_col + width {
            break;
        }

        result.push(ch);
        current_col += ch_width;
    }

    result
}

pub struct View {
    pub offset_row: usize,    // 視窗頂部顯示的行號（邏輯行）
    pub offset_visual: usize, // 頂部邏輯行捲出畫面上方的視覺行數（單行模式為 0）
    pub offset_col: usize,    // 水平偏移（單行模式用）
    pub show_line_numbers: bool,
    pub wrap_mode: bool, // 換行模式（true=多行換行, false=單行水平滾動）
    pub screen_rows: usize,
    pub screen_cols: usize,
    // 行快取：從 offset_row 起往下的數行
    line_layout_cache: Vec<Option<LineLayout>>,
    // 除錯模式：頂端顯示欄位尺規
    debug_ruler: bool,
}

impl View {
    /// Show the column ruler above the text (debug mode).
    pub fn set_debug_ruler(&mut self, on: bool) {
        self.debug_ruler = on;
    }

    /// 從 Terminal 建立 View（自動取得終端尺寸）
    pub fn new(terminal: &Terminal) -> Self {
        let (cols, rows) = terminal.size();
        let screen_rows = rows.saturating_sub(1) as usize; // 減去狀態欄
        let cache_size = screen_rows.max(1) * CACHE_MULTIPLIER;

        Self {
            offset_row: 0,
            offset_visual: 0,
            offset_col: 0,
            show_line_numbers: true,
            wrap_mode: true,
            screen_rows,
            screen_cols: cols as usize,
            line_layout_cache: vec![None; cache_size],
            debug_ruler: false,
        }
    }

    /// 使用指定尺寸建立 View（不需要 Terminal）
    ///
    /// # Arguments
    /// * `rows` - 螢幕行數（不含狀態欄）
    /// * `cols` - 螢幕列數
    ///
    /// # Example
    /// ```
    /// use wedi_core::View;
    /// let view = View::new_simple(24, 80);
    /// ```
    pub fn new_simple(rows: usize, cols: usize) -> Self {
        let cache_size = rows.max(1) * CACHE_MULTIPLIER;

        Self {
            offset_row: 0,
            offset_visual: 0,
            offset_col: 0,
            show_line_numbers: true,
            wrap_mode: true,
            screen_rows: rows,
            screen_cols: cols,
            line_layout_cache: vec![None; cache_size],
            debug_ruler: false,
        }
    }

    /// 調整視圖尺寸
    ///
    /// # Arguments
    /// * `rows` - 新的螢幕行數
    /// * `cols` - 新的螢幕列數
    pub fn resize(&mut self, rows: usize, cols: usize) {
        self.screen_rows = rows;
        self.screen_cols = cols;
        self.invalidate_cache();
    }

    /// 完全清空緩存（用於大範圍變更或視窗調整）
    pub fn invalidate_cache(&mut self) {
        let cache_size = self.screen_rows.max(1) * CACHE_MULTIPLIER;
        self.line_layout_cache.clear();
        self.line_layout_cache.resize(cache_size, None);
    }

    /// 部分失效：僅清除指定邏輯行的緩存（用於單行編輯）
    pub fn invalidate_line(&mut self, logical_row: usize) {
        if logical_row < self.offset_row {
            return; // 不在可見範圍內，無需清除
        }

        let cache_index = logical_row.saturating_sub(self.offset_row);
        if cache_index < self.line_layout_cache.len() {
            self.line_layout_cache[cache_index] = None;
        }
    }

    pub fn update_size(&mut self) {
        let size = crossterm::terminal::size().unwrap_or((80, 24));
        let new_screen_rows = size.1.saturating_sub(1) as usize;
        let new_screen_cols = size.0 as usize;

        if self.screen_rows != new_screen_rows || self.screen_cols != new_screen_cols {
            self.screen_rows = new_screen_rows;
            self.screen_cols = new_screen_cols;
            self.invalidate_cache(); // 寬度或高度改變時使快取失效
        }
    }

    pub fn render(
        &mut self,
        buffer: &RopeBuffer,
        cursor: &Cursor,
        selection: Option<&Selection>,
        search: Option<&SearchHighlight>,
        message: Option<&str>,
        #[cfg(feature = "syntax-highlighting")] highlighted_lines: Option<
            &std::collections::HashMap<usize, String>,
        >,
    ) -> Result<()> {
        // 捲動由呼叫端在計算高亮前先以 scroll_if_needed 完成，這裡不重複
        let has_debug_ruler = self.debug_ruler;

        // 整個畫面寫入同一個緩衝區，每幀只 flush 一次（減少系統呼叫與閃爍）
        let out = io::stdout();
        let mut stdout = io::BufWriter::with_capacity(64 * 1024, out.lock());

        queue!(stdout, cursor::Hide)?;
        queue!(stdout, cursor::MoveTo(0, 0))?;

        let ruler_offset = if has_debug_ruler {
            self.render_column_ruler(&mut stdout, buffer)?;
            1
        } else {
            0
        };

        let line_num_width = self.calculate_line_number_width(buffer);
        let available_width = self.get_available_width(buffer);

        // 計算選擇範圍（轉換為視覺列）
        let sel_visual_range = selection.map(|sel| self.selection_visual_range(buffer, sel));

        let mut screen_row = ruler_offset;
        let mut file_row = self.offset_row;

        while screen_row < self.screen_rows && file_row < buffer.line_count() {
            // 先補上快取，之後以參照借用，不必每行複製 LineLayout
            self.fill_layout_cache(buffer, file_row);
            let uncached;
            let layout: &LineLayout = match self.cached_layout(file_row) {
                Some(layout) => layout,
                None => {
                    // 空行或超出範圍
                    uncached = LineLayout::new(buffer, file_row, available_width, self.wrap_mode)
                        .unwrap_or_else(|| LineLayout {
                            visual_lines: vec![String::new()],
                            visual_height: 1,
                            logical_to_visual: vec![0],
                        });
                    &uncached
                }
            };

            let row_matches = search
                .map(|s| row_matches(buffer, file_row, s))
                .unwrap_or_default();
            #[cfg(feature = "syntax-highlighting")]
            let highlighted = highlighted_lines.and_then(|h| h.get(&file_row));

            // 僅包含選取的行退化為逐字符反白渲染；其餘行維持語法高亮
            let row_selection = sel_visual_range
                .filter(|&((start_row, _), (end_row, _))| (start_row..=end_row).contains(&file_row))
                .map(|(start, end)| {
                    let from = if file_row == start.0 { start.1 } else { 0 };
                    let to = if file_row == end.0 { end.1 } else { usize::MAX };
                    from..to
                });

            // 頂端行捲出畫面上方的視覺行不畫
            let hidden = if file_row == self.offset_row {
                self.offset_visual
            } else {
                0
            };
            let hidden_cols = layout
                .visual_lines
                .iter()
                .take(hidden)
                .map(|line| visual_width(line))
                .sum();
            // 先切出可見的一段，長行才不必每列都從行首掃描
            #[cfg(feature = "syntax-highlighting")]
            let visible = highlighted.filter(|_| hidden > 0).map(|line| {
                slice_ansi_text(line, hidden_cols, self.screen_rows * self.screen_cols)
            });
            #[cfg(feature = "syntax-highlighting")]
            let (highlighted, highlighted_from) = match &visible {
                Some(visible) => (Some(visible), hidden_cols),
                None => (highlighted, 0),
            };

            let mut next_col = hidden_cols;
            for (visual_idx, visual_line) in layout.visual_lines.iter().enumerate().skip(hidden) {
                // 這個 visual_line 在邏輯行中的視覺起始位置
                let start_col = next_col;
                next_col += visual_width(visual_line);
                if visual_idx > hidden {
                    screen_row += 1;
                }
                if screen_row >= self.screen_rows {
                    break;
                }
                queue!(stdout, cursor::MoveTo(0, screen_row as u16))?;

                if self.show_line_numbers {
                    // 行號只標在第一個視覺行
                    if visual_idx == 0 {
                        let line_num =
                            format!("{:>width$} ", file_row + 1, width = line_num_width - 1);
                        queue!(stdout, style::SetForegroundColor(Color::DarkGrey))?;
                        queue!(stdout, style::Print(&line_num))?;
                        queue!(stdout, style::ResetColor)?;
                    } else {
                        for _ in 0..line_num_width {
                            queue!(stdout, style::Print(" "))?;
                        }
                    }
                }

                if row_selection.is_some() || !row_matches.is_empty() {
                    self.draw_marked_line(
                        &mut stdout,
                        visual_line,
                        start_col,
                        available_width,
                        row_selection.clone().unwrap_or(0..0),
                        &row_matches,
                    )?;
                } else {
                    let plain = || {
                        if self.wrap_mode {
                            visual_line.to_string()
                        } else {
                            slice_visible_text(visual_line, self.offset_col, available_width)
                        }
                    };
                    #[cfg(feature = "syntax-highlighting")]
                    let text = highlighted.map_or_else(plain, |line| {
                        if self.wrap_mode {
                            slice_ansi_text(
                                line,
                                start_col - highlighted_from,
                                visual_width(visual_line),
                            )
                        } else {
                            slice_ansi_text(line, self.offset_col, available_width)
                        }
                    });
                    #[cfg(not(feature = "syntax-highlighting"))]
                    let text = plain();
                    queue!(stdout, style::Print(text))?;
                }

                queue!(
                    stdout,
                    crossterm::terminal::Clear(crossterm::terminal::ClearType::UntilNewLine)
                )?;
            }

            screen_row += 1;
            file_row += 1;
        }

        // 畫底部的 ~ 行
        while screen_row < self.screen_rows {
            queue!(stdout, cursor::MoveTo(0, screen_row as u16))?;
            queue!(stdout, style::SetForegroundColor(Color::DarkGrey))?;
            queue!(stdout, style::Print("~"))?;
            queue!(stdout, style::ResetColor)?;
            queue!(
                stdout,
                crossterm::terminal::Clear(crossterm::terminal::ClearType::UntilNewLine)
            )?;
            screen_row += 1;
        }

        self.render_status_bar(&mut stdout, buffer, selection.is_some(), message, cursor)?;

        // 移動終端光標到當前cursor位置
        let ruler_offset = if has_debug_ruler { 1 } else { 0 };
        let (cursor_x, cursor_y) = self.get_cursor_visual_position(cursor, buffer);
        let cursor_y = cursor_y + ruler_offset;
        queue!(stdout, cursor::MoveTo(cursor_x as u16, cursor_y as u16))?;

        queue!(stdout, cursor::Show)?;
        stdout.flush()?;
        Ok(())
    }

    /// 選取的起訖點，欄位轉換為視覺列
    fn selection_visual_range(
        &self,
        buffer: &RopeBuffer,
        sel: &Selection,
    ) -> ((usize, usize), (usize, usize)) {
        let to_visual = |(row, col): (usize, usize)| match buffer.line(row) {
            Some(line) => {
                let line = line.to_string();
                let line = line.trim_end_matches(['\n', '\r']);
                (row, self.logical_col_to_visual_col(line, col))
            }
            None => (row, col),
        };
        (
            to_visual(sel.start.min(sel.end)),
            to_visual(sel.start.max(sel.end)),
        )
    }

    /// 逐字符繪製含選取或搜尋匹配的視覺行；選取樣式優先。欄位皆為邏輯行內的視覺列
    fn draw_marked_line(
        &self,
        out: &mut impl Write,
        visual_line: &str,
        start_col: usize,
        available_width: usize,
        selected: std::ops::Range<usize>,
        matches: &[(usize, usize, bool)],
    ) -> Result<()> {
        let mut col = start_col;
        for ch in visual_line.chars() {
            let ch_width = display_width(ch);

            // 單行模式：跳過 offset_col 之前的字符，超出可見範圍則停止
            if !self.wrap_mode && col + ch_width <= self.offset_col {
                col += ch_width;
                continue;
            }
            if !self.wrap_mode && col >= self.offset_col + available_width {
                break;
            }

            if selected.contains(&col) {
                queue!(
                    out,
                    style::SetAttribute(Attribute::Reverse),
                    style::Print(ch),
                    style::SetAttribute(Attribute::NoReverse)
                )?;
            } else if let Some(&(_, _, is_current)) = matches
                .iter()
                .find(|&&(start, end, _)| (start..end).contains(&col))
            {
                let bg = if is_current {
                    Color::Yellow
                } else {
                    Color::DarkYellow
                };
                queue!(
                    out,
                    style::SetBackgroundColor(bg),
                    style::SetForegroundColor(Color::Black),
                    style::Print(ch),
                    style::ResetColor
                )?;
            } else {
                queue!(out, style::Print(ch))?;
            }

            col += ch_width;
        }
        Ok(())
    }

    pub fn scroll_if_needed(
        &mut self,
        cursor: &Cursor,
        buffer: &RopeBuffer,
        has_debug_ruler: bool,
    ) {
        // 水平滾動（單行模式）
        self.scroll_horizontal_if_needed(cursor, buffer);

        // 編輯、調整尺寸或切換模式後，頂端行可能變矮
        self.fill_layout_cache(buffer, self.offset_row);
        self.offset_visual = self
            .offset_visual
            .min(self.visual_height(buffer, self.offset_row) - 1);

        self.fill_layout_cache(buffer, cursor.row);
        let cursor_visual = cursor
            .visual_line_index
            .min(self.visual_height(buffer, cursor.row) - 1);
        let target = (cursor.row, cursor_visual);

        // 向上滾動：光標的視覺行成為頂端
        if target < (self.offset_row, self.offset_visual) {
            self.set_top(target);
            return;
        }

        let effective_rows = self.get_effective_screen_rows(has_debug_ruler);

        // 大幅跳轉優化：如果跳轉距離超過 3 個螢幕高度，不計算中間所有行的視覺高度，
        // 直接讓光標位於螢幕中間偏上的位置，這樣用戶可以看到光標上下文
        let rows_above = if cursor.row - self.offset_row > effective_rows * 3 {
            effective_rows / 3
        } else {
            // 光標下方保留一列
            let max_above = effective_rows.saturating_sub(2);
            for row in self.offset_row..cursor.row {
                self.fill_layout_cache(buffer, row);
            }
            if self.rows_from_top(buffer, target) <= max_above {
                return;
            }
            max_above
        };
        self.set_top(self.visual_row_above(buffer, target, rows_above));
    }

    /// 設定畫面頂端的 (邏輯行, 視覺行)，保留仍在快取範圍內的行佈局
    fn set_top(&mut self, (row, visual): (usize, usize)) {
        match row.checked_sub(self.offset_row) {
            Some(n) if n < self.line_layout_cache.len() => {
                self.line_layout_cache[..n].fill(None);
                self.line_layout_cache.rotate_left(n);
            }
            _ => self.invalidate_cache(),
        }
        self.offset_row = row;
        self.offset_visual = visual;
    }

    /// 從畫面頂端到 (邏輯行, 視覺行) 的視覺行數；目標不可在頂端之上
    fn rows_from_top(&self, buffer: &RopeBuffer, (row, visual): (usize, usize)) -> usize {
        let above: usize = (self.offset_row..row)
            .map(|r| self.visual_height(buffer, r))
            .sum();
        (above + visual).saturating_sub(self.offset_visual)
    }

    /// 從 (邏輯行, 視覺行) 往上 count 個視覺行的位置，最多到檔案開頭
    pub(crate) fn visual_row_above(
        &self,
        buffer: &RopeBuffer,
        (mut row, mut visual): (usize, usize),
        mut count: usize,
    ) -> (usize, usize) {
        while count > visual && row > 0 {
            count -= visual + 1;
            row -= 1;
            visual = self.visual_height(buffer, row) - 1;
        }
        (row, visual.saturating_sub(count))
    }

    /// 從 (邏輯行, 視覺行) 往下 count 個視覺行的位置，最多到檔案的最後一個視覺行
    pub(crate) fn visual_row_below(
        &self,
        buffer: &RopeBuffer,
        (mut row, mut visual): (usize, usize),
        mut count: usize,
    ) -> (usize, usize) {
        loop {
            let last = self.visual_height(buffer, row) - 1;
            if visual + count <= last || row + 1 >= buffer.line_count() {
                return (row, (visual + count).min(last));
            }
            count -= last + 1 - visual;
            row += 1;
            visual = 0;
        }
    }

    /// 水平滾動（單行模式專用）
    pub fn scroll_horizontal_if_needed(&mut self, cursor: &Cursor, buffer: &RopeBuffer) {
        if self.wrap_mode {
            self.offset_col = 0;
            return;
        }

        let available_width = self.get_available_width(buffer);

        // 計算游標的視覺列
        let line = buffer
            .line(cursor.row)
            .map(|s| s.to_string())
            .unwrap_or_default();
        let line = line.trim_end_matches(['\n', '\r']);
        let cursor_visual_col = self.logical_col_to_visual_col(line, cursor.col);

        // 極窄視窗時縮小邊界，避免 available_width - MARGIN 下溢
        let margin = HORIZONTAL_SCROLL_MARGIN.min(available_width / 2);
        let right_edge = available_width.saturating_sub(margin).max(1);

        // 游標超出右邊界
        if cursor_visual_col >= self.offset_col + right_edge {
            self.offset_col = cursor_visual_col.saturating_sub(right_edge - 1);
        }

        // 游標超出左邊界
        if cursor_visual_col < self.offset_col + margin {
            self.offset_col = cursor_visual_col.saturating_sub(margin);
        }
    }

    fn render_status_bar(
        &self,
        stdout: &mut impl Write,
        buffer: &RopeBuffer,
        has_selection: bool,
        message: Option<&str>,
        cursor: &Cursor,
    ) -> Result<()> {
        queue!(stdout, cursor::MoveTo(0, self.screen_rows as u16))?;

        queue!(stdout, style::SetBackgroundColor(Color::DarkGrey))?;
        queue!(stdout, style::SetForegroundColor(Color::White))?;

        let modified = if buffer.is_modified() {
            " [modified]"
        } else {
            ""
        };
        let filepath = buffer.file_display_path();

        let mode_indicator = if has_selection {
            " [Selection Mode]"
        } else {
            ""
        };

        let status = if let Some(msg) = message {
            format!(" {}{}  - {}", modified, mode_indicator, msg)
        } else {
            format!(
                " {}{}  Line {}/{}  Ctrl+S:Save Ctrl+Q:Quit F1:Help",
                modified,
                mode_indicator,
                cursor.row + 1,
                buffer.line_count()
            )
        };

        // 檔名與訊息可能含控制字元，不可原樣送到終端
        let status = visible_text(&status);
        // 路徑靠右：在左側內容與路徑之間填充空白
        let right = visible_text(&format!(" {} ", filepath));
        let left_width = visual_width(&status);
        let right_width = visual_width(&right);
        let total = left_width + right_width;

        let status = if total <= self.screen_cols {
            // 中間填空白讓路徑靠右
            let padding = self.screen_cols - total;
            format!("{}{:padding$}{}", status, "", right, padding = padding)
        } else if left_width < self.screen_cols {
            // 空間不足時截斷路徑
            let available = self.screen_cols - left_width;
            let mut right_truncated = String::new();
            let mut w = 0usize;
            // 從路徑頭部加省略號後截取能放入的部分
            let truncated_prefix = "…";
            let prefix_w = visual_width(truncated_prefix);
            right_truncated.push_str(truncated_prefix);
            w += prefix_w;
            let right_chars: Vec<char> = right.chars().collect();
            // 跳過前面放不下的字元，從後段開始
            let skip = {
                let mut skip_idx = 0;
                let mut total_w = visual_width(&right);
                while total_w + prefix_w > available && skip_idx < right_chars.len() {
                    let cw = display_width(right_chars[skip_idx]);
                    total_w -= cw;
                    skip_idx += 1;
                }
                skip_idx
            };
            for ch in right_chars.into_iter().skip(skip) {
                let cw = display_width(ch);
                if w + cw > available {
                    break;
                }
                right_truncated.push(ch);
                w += cw;
            }
            let padding = available - w;
            format!(
                "{}{:padding$}{}",
                status,
                "",
                right_truncated,
                padding = padding
            )
        } else {
            // 左側本身就超寬，直接截斷
            let mut result = String::new();
            let mut current_width = 0;
            for ch in status.chars() {
                let ch_width = display_width(ch);
                if current_width + ch_width > self.screen_cols {
                    break;
                }
                result.push(ch);
                current_width += ch_width;
            }
            result
        };

        queue!(stdout, style::Print(status))?;
        queue!(stdout, style::ResetColor)?;

        Ok(())
    }

    pub fn toggle_line_numbers(&mut self) {
        self.show_line_numbers = !self.show_line_numbers;
        self.wrap_mode = self.show_line_numbers; // 連動切換換行模式
        self.offset_col = 0; // 重置水平偏移
        self.invalidate_cache();
    }

    /// 切換顯示模式（單行/多行），不影響行號顯示
    pub fn toggle_display_mode(&mut self) {
        self.wrap_mode = !self.wrap_mode;
        self.offset_col = 0; // 重置水平偏移
        self.invalidate_cache();
    }

    /// 獲取當前顯示模式名稱
    pub fn get_display_mode_name(&self) -> &'static str {
        if self.wrap_mode {
            "Multi-line (Wrap)"
        } else {
            "Single-line (Scroll)"
        }
    }

    /// 計算行號寬度（包含右側空格）
    fn calculate_line_number_width(&self, buffer: &RopeBuffer) -> usize {
        if self.show_line_numbers {
            buffer.line_count().to_string().len() + 1
        } else {
            0
        }
    }

    /// 獲取可用於顯示內容的寬度（扣除行號寬度）
    pub fn get_available_width(&self, buffer: &RopeBuffer) -> usize {
        let line_num_width = self.calculate_line_number_width(buffer);
        self.screen_cols
            .saturating_sub(line_num_width)
            .saturating_sub(1)
    }

    /// 取得快取中的行佈局；row 在 offset_row 之上或超出快取範圍時回傳 None
    fn cached_layout(&self, row: usize) -> Option<&LineLayout> {
        let cache_index = row.checked_sub(self.offset_row)?;
        self.line_layout_cache.get(cache_index)?.as_ref()
    }

    /// 補上該行的快取；不在快取範圍內則不動作
    fn fill_layout_cache(&mut self, buffer: &RopeBuffer, row: usize) {
        let available_width = self.get_available_width(buffer);
        let Some(cache_index) = row.checked_sub(self.offset_row) else {
            return;
        };
        if let Some(slot @ None) = self.line_layout_cache.get_mut(cache_index) {
            *slot = LineLayout::new(buffer, row, available_width, self.wrap_mode);
        }
    }

    /// 該邏輯行佔幾個視覺行（至少 1）
    fn visual_height(&self, buffer: &RopeBuffer, row: usize) -> usize {
        // 只需要高度：優先借用快取，不複製 LineLayout
        match self.cached_layout(row) {
            Some(layout) => layout.visual_height,
            None => LineLayout::new(
                buffer,
                row,
                self.get_available_width(buffer),
                self.wrap_mode,
            )
            .map_or(1, |layout| layout.visual_height),
        }
    }

    /// 計算指定邏輯行的視覺行分割（給其他模組用，不依賴 cache 也可以）
    pub fn calculate_visual_lines_for_row(&self, buffer: &RopeBuffer, row: usize) -> Vec<String> {
        if row >= buffer.line_count() {
            return vec![String::new()];
        }

        // 如果 row 剛好在快取範圍內，優先使用快取
        if let Some(layout) = self.cached_layout(row) {
            return layout.visual_lines.clone();
        }

        let available_width = self.get_available_width(buffer);
        let line = buffer.line(row).map(|s| s.to_string()).unwrap_or_default();
        let mut line = line;
        while matches!(line.chars().last(), Some('\n' | '\r')) {
            line.pop();
        }

        let (displayed_line, _) = expand_tabs_and_build_map(&line);
        if self.wrap_mode {
            wrap_line(&displayed_line, available_width)
        } else {
            vec![displayed_line]
        }
    }

    /// 將邏輯列轉換為視覺列（考慮 Tab 展開和字符寬度）
    pub fn logical_col_to_visual_col(&self, line: &str, logical_col: usize) -> usize {
        // 這個函式目前只拿到一行字串，不知道 row，無法用 cache。
        // 保留原來的行為：直接掃一遍。
        let mut visual_col = 0;
        for (idx, ch) in line.chars().enumerate() {
            if idx >= logical_col {
                break;
            }
            visual_col += display_width(ch);
        }
        visual_col
    }

    /// 從視覺行索引和視覺列轉換為邏輯列
    pub fn visual_to_logical_col(
        &self,
        buffer: &RopeBuffer,
        row: usize,
        visual_line_index: usize,
        visual_col: usize,
    ) -> usize {
        // 優先使用快取（如果該行目前在視窗 cache 內）
        if let Some(layout) = self.cached_layout(row) {
            if visual_line_index >= layout.visual_lines.len() {
                return 0;
            }

            // 計算前面視覺行的總視覺寬度
            let mut accumulated_width = 0;
            for line in layout.visual_lines.iter().take(visual_line_index) {
                accumulated_width += visual_width(line);
            }

            // 加上當前視覺行內的列位置
            let col_in_visual =
                visual_col.min(visual_width(&layout.visual_lines[visual_line_index]));
            let visual_col_total = accumulated_width + col_in_visual;

            // 在 logical_to_visual 中尋找「視覺座標 >= visual_col_total」的最小 logical_col
            let mut logical_col = 0;
            for (idx, &vcol) in layout.logical_to_visual.iter().enumerate() {
                if vcol > visual_col_total {
                    break;
                }
                logical_col = idx;
            }
            return logical_col;
        }

        // 若不在 cache 範圍，退回原本的計算方式（慢但安全）
        let visual_lines = self.calculate_visual_lines_for_row(buffer, row);

        if visual_line_index >= visual_lines.len() {
            return 0;
        }

        // 計算前面視覺行的總視覺寬度
        let mut accumulated_width = 0;
        for line in visual_lines.iter().take(visual_line_index) {
            accumulated_width += visual_width(line);
        }

        let col_in_visual = visual_col.min(visual_width(&visual_lines[visual_line_index]));
        let visual_col_total = accumulated_width + col_in_visual;

        if let Some(line) = buffer.line(row) {
            let mut line_str = line.to_string();
            while matches!(line_str.chars().last(), Some('\n' | '\r')) {
                line_str.pop();
            }

            let mut logical_col = 0;
            let mut current_visual = 0;

            for ch in line_str.chars() {
                if current_visual >= visual_col_total {
                    break;
                }

                current_visual += display_width(ch);

                logical_col += 1;
            }

            logical_col
        } else {
            0
        }
    }

    /// 實際可用於顯示文本的螢幕行數（扣除 debug 標尺）
    pub fn get_effective_screen_rows(&self, has_debug_ruler: bool) -> usize {
        if has_debug_ruler {
            self.screen_rows.saturating_sub(1)
        } else {
            self.screen_rows
        }
    }

    /// 獲取cursor的視覺位置（螢幕座標）
    pub fn get_cursor_visual_position(
        &self,
        cursor: &Cursor,
        buffer: &RopeBuffer,
    ) -> (usize, usize) {
        let line_num_width = self.calculate_line_number_width(buffer);

        // 計算cursor所在的螢幕行；scroll_if_needed 保證它在畫面內，超出時返回最後一行
        let screen_y = self
            .rows_from_top(buffer, (cursor.row, cursor.visual_line_index))
            .min(self.screen_rows.saturating_sub(1));

        // 計算cursor在視覺行內的x位置
        let visual_lines = self.calculate_visual_lines_for_row(buffer, cursor.row);
        let mut screen_x = line_num_width;

        if cursor.visual_line_index < visual_lines.len() {
            // 計算前面視覺行的累計寬度
            let mut accumulated_width = 0;
            for line in visual_lines.iter().take(cursor.visual_line_index) {
                accumulated_width += visual_width(line);
            }

            // cursor在整個邏輯行中的視覺col
            let line_str = buffer
                .line(cursor.row)
                .map(|s| s.to_string())
                .unwrap_or_default();
            let line_str = line_str.trim_end_matches(['\n', '\r']);
            let cursor_visual_col = self.logical_col_to_visual_col(line_str, cursor.col);

            // 在當前視覺行內的col
            let visual_col_in_line = cursor_visual_col.saturating_sub(accumulated_width);

            // 單行模式：減去水平偏移
            let adjusted_col = if self.wrap_mode {
                visual_col_in_line
            } else {
                visual_col_in_line.saturating_sub(self.offset_col)
            };

            // 加上行號寬度
            screen_x += adjusted_col;
        }

        (screen_x, screen_y)
    }

    /// 渲染列標尺（顯示列位置個位數字）
    fn render_column_ruler(&self, stdout: &mut impl Write, buffer: &RopeBuffer) -> Result<()> {
        queue!(stdout, cursor::MoveTo(0, 0))?;
        queue!(stdout, style::SetForegroundColor(Color::DarkGrey))?;

        let line_num_width = self.calculate_line_number_width(buffer);

        for _ in 0..line_num_width {
            queue!(stdout, style::Print(" "))?;
        }

        let available_cols = self
            .screen_cols
            .saturating_sub(line_num_width)
            .saturating_sub(1);
        for col in 0..available_cols {
            let digit = col % 10;
            queue!(stdout, style::Print(digit))?;
        }

        queue!(stdout, style::ResetColor)?;
        Ok(())
    }
}

/// 將行按可用寬度切分成多個視覺行（共用）
fn wrap_line(line: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![String::new()];
    }

    let mut result = Vec::new();
    let mut current_line = String::new();
    let mut current_width = 0;

    for ch in line.chars() {
        let char_width = display_width(ch);

        if current_width + char_width > max_width && !current_line.is_empty() {
            result.push(current_line);
            current_line = String::new();
            current_width = 0;
        }

        current_line.push(ch);
        current_width += char_width;
    }

    if !current_line.is_empty() {
        result.push(current_line);
    }

    if result.is_empty() {
        result.push(String::new());
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_bar_and_layout_emit_no_control_chars() {
        // B25：檔名、訊息、內容中的 OSC 序列不可送到終端
        let osc = "\x1b]2;PWNED\x07";
        let mut buffer = RopeBuffer::new();
        buffer.insert(0, osc);
        let layout = LineLayout::new(&buffer, 0, 80, true).unwrap();
        assert_eq!(layout.visual_lines, ["␛]2;PWNED␇"]);
        assert_eq!(*layout.logical_to_visual.last().unwrap(), osc.len());

        let dir = tempfile::TempDir::new().unwrap();
        let config = crate::buffer::EncodingConfig {
            read_encoding: None,
            save_encoding: None,
        };
        let path = dir.path().join(format!("f{osc}"));
        let buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
        // 寬到放得下完整路徑，窄到走截斷分支
        for cols in [400, 60, 20] {
            let view = View::new(&Terminal::with_size((cols, 10)));
            let mut out = Vec::new();
            view.render_status_bar(&mut out, &buffer, false, Some(osc), &Cursor::new())
                .unwrap();
            let out = String::from_utf8(out).unwrap();
            assert!(!out.contains("\x1b]") && !out.contains('\x07'), "{out:?}");
            assert!(out.contains("␛]2;"));
        }
    }

    #[test]
    fn test_horizontal_scroll_survives_tiny_widths() {
        // 稽核 F32：available_width - MARGIN 在 5 欄以下曾下溢（debug build panic）
        let mut buffer = RopeBuffer::new();
        buffer.insert(0, "0123456789abcdefghij");
        let mut cursor = Cursor::new();
        cursor.col = 15;
        for cols in 0..12 {
            let mut view = View::new_simple(5, cols);
            view.wrap_mode = false;
            view.scroll_horizontal_if_needed(&cursor, &buffer);
            assert!(view.offset_col <= cursor.col);
        }
    }
}
