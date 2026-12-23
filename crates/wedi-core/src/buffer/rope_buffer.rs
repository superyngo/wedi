use anyhow::{Context, Result};
use ropey::{Rope, RopeSlice};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::history::{Action, History};
use super::EncodingConfig;
use crate::debug_log;

pub struct RopeBuffer {
    rope: Rope,
    file_path: Option<PathBuf>,
    display_path: String, // 狀態列顯示的絕對路徑；載入與存檔時計算，避免每幀 canonicalize
    modified: bool,
    history: History,
    saved_id: u64,               // 存檔時最新的歷史群組 id（用於判斷是否回到存檔點）
    changed_from: Option<usize>, // 上次取用後最早被修改的行（供語法高亮快取失效）
    read_encoding: &'static encoding_rs::Encoding, // 讀取編碼
    save_encoding: &'static encoding_rs::Encoding, // 存檔編碼
    bom: bool,                   // 以讀取編碼存檔時是否寫 BOM（原檔有，或新的 UTF-16 檔）
    lossy: bool,                 // 讀檔解碼時有無效位元組被替換為 U+FFFD
    disk: DiskStamp,             // 載入或存檔當下磁碟檔案的狀態（偵測外部修改）
}

/// Size and modification time of a file, `None` if it does not exist.
type DiskStamp = Option<(u64, Option<SystemTime>)>;

impl RopeBuffer {
    pub fn new() -> Self {
        // 新建文件默认使用系统 ANSI 编码
        // 可通过 --dec 或 --en 参数覆盖
        let system_enc = Self::get_system_ansi_encoding();

        // Debug 模式：显示新建文件的默认编码
        crate::debug_log!("RopeBuffer::new()");
        crate::debug_log!("  System default encoding: {}", system_enc.name());

        Self {
            rope: Rope::new(),
            file_path: None,
            display_path: "[No Name]".to_string(),
            modified: false,
            history: History::default(),
            saved_id: 0,
            changed_from: None,
            read_encoding: system_enc,
            save_encoding: system_enc,
            bom: false,
            lossy: false,
            disk: None,
        }
    }

    /// 根據系統區域設置獲取 ANSI 編碼
    pub fn get_system_ansi_encoding() -> &'static encoding_rs::Encoding {
        // 跨平台編碼檢測策略
        // Windows: 使用 WinAPI 讀取 CodePage
        // Linux/macOS: 讀取 locale，解析 charset（大多是 UTF-8）
        // 若無法判斷 → fallback = UTF-8

        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Globalization::GetACP;
            use windows_sys::Win32::System::Console::{GetConsoleCP, GetConsoleOutputCP};

            // 檢查多個代碼頁來源
            let console_input_cp = unsafe { GetConsoleCP() };
            let console_output_cp = unsafe { GetConsoleOutputCP() };
            let system_acp = unsafe { GetACP() };

            crate::debug_log!("Detecting system encoding on Windows:");
            crate::debug_log!("  Console Input CP (GetConsoleCP): {}", console_input_cp);
            crate::debug_log!(
                "  Console Output CP (GetConsoleOutputCP): {}",
                console_output_cp
            );
            crate::debug_log!("  System ANSI CP (GetACP): {}", system_acp);

            // 優先使用控制台輸出代碼頁，如果是 0 則回退到系統 ANSI 代碼頁
            let cp = if console_output_cp != 0 {
                crate::debug_log!("  Using Console Output CP: {}", console_output_cp);
                console_output_cp
            } else {
                crate::debug_log!("  Console CP is 0, using System ANSI CP: {}", system_acp);
                system_acp
            };

            let encoding = match cp {
                65001 => {
                    crate::debug_log!("  Using UTF-8 (CP 65001)");
                    encoding_rs::UTF_8
                }
                936 => {
                    crate::debug_log!("  Using GBK (CP 936)");
                    encoding_rs::GBK
                }
                950 => {
                    // 中文(繁體) - Big5
                    crate::debug_log!("  Using Big5 (CP 950)");
                    if let Some(enc) = encoding_rs::Encoding::for_label(b"big5") {
                        enc
                    } else {
                        encoding_rs::UTF_8
                    }
                }
                932 => {
                    crate::debug_log!("  Using Shift_JIS (CP 932)");
                    encoding_rs::SHIFT_JIS
                }
                949 => {
                    // 韓文 - EUC-KR
                    crate::debug_log!("  Using EUC-KR (CP 949)");
                    if let Some(enc) = encoding_rs::Encoding::for_label(b"euc-kr") {
                        enc
                    } else {
                        encoding_rs::UTF_8
                    }
                }
                1252 => {
                    crate::debug_log!("  Using Windows-1252 (CP 1252)");
                    encoding_rs::WINDOWS_1252
                }
                _ => {
                    crate::debug_log!("  Unknown code page, using UTF-8 as fallback");
                    encoding_rs::UTF_8
                }
            };

            encoding
        }

        #[cfg(not(target_os = "windows"))]
        {
            use std::env;

            // 在 Unix-like 系統上，讀取 locale 設置
            // 優先級: LC_ALL > LC_CTYPE > LANG
            let locale_vars = ["LC_ALL", "LC_CTYPE", "LANG"];

            crate::debug_log!("Detecting system encoding on Unix-like system:");

            for var in &locale_vars {
                if let Ok(locale) = env::var(var) {
                    crate::debug_log!("  {} = {}", var, locale);

                    // 解析 locale 字符串，提取 charset 部分
                    // 格式如: zh_CN.UTF-8, en_US.UTF-8, zh_TW.Big5 等
                    if let Some(charset_start) = locale.find('.') {
                        let charset = &locale[charset_start + 1..];

                        crate::debug_log!("  Detected charset: {}", charset);

                        match charset.to_uppercase().as_str() {
                            "UTF-8" => {
                                crate::debug_log!("  Using UTF-8");
                                return encoding_rs::UTF_8;
                            }
                            "GBK" | "GB2312" | "GB18030" => {
                                crate::debug_log!("  Using GBK");
                                return encoding_rs::GBK;
                            }
                            "BIG5" => {
                                if let Some(enc) = encoding_rs::Encoding::for_label(b"big5") {
                                    crate::debug_log!("  Using Big5");
                                    return enc;
                                }
                            }
                            "SHIFT_JIS" | "SJIS" => {
                                crate::debug_log!("  Using Shift_JIS");
                                return encoding_rs::SHIFT_JIS;
                            }
                            "EUC-KR" => {
                                if let Some(enc) = encoding_rs::Encoding::for_label(b"euc-kr") {
                                    crate::debug_log!("  Using EUC-KR");
                                    return enc;
                                }
                            }
                            _ => {
                                crate::debug_log!("  Unknown charset, continuing...");
                            } // 繼續檢查其他變數
                        }
                    }
                }
            }

            // 若無法從 locale 判斷，預設使用 UTF-8
            crate::debug_log!("  No valid locale found, using UTF-8 as fallback");
            encoding_rs::UTF_8
        }
    }

    pub fn from_file_with_encoding(path: &Path, encoding_config: &EncodingConfig) -> Result<Self> {
        // 先記錄磁碟狀態再讀取：讀取途中的外部修改也會被偵測到
        let disk = disk_stamp(path);
        // 如果文件存在，讀取內容；否則創建空緩衝區
        let (rope, detected_encoding, modified, bom, lossy) = if path.exists() {
            let bytes = fs::read(path)
                .with_context(|| format!("Failed to read file: {}", path.display()))?;

            // 優先級：BOM > 用戶指定 > 有效的 UTF-8 > 系統預設
            let bom = encoding_rs::Encoding::for_bom(&bytes);
            let bom_length = bom.map_or(0, |(_, len)| len);
            let (read_encoding, source) = if let Some((enc, _)) = bom {
                (enc, "BOM")
            } else if let Some(enc) = encoding_config.read_encoding {
                (enc, "user specified")
            } else if std::str::from_utf8(&bytes).is_ok() {
                (encoding_rs::UTF_8, "valid UTF-8")
            } else {
                (Self::get_system_ansi_encoding(), "system default")
            };
            debug_log!("  File: {}", path.display());
            debug_log!("  Using decoding: {} ({})", read_encoding.name(), source);

            // 解碼為 UTF-8；BOM 已處理，不讓 encoding_rs 再依內容改換編碼
            let (decoded, had_errors) =
                read_encoding.decode_without_bom_handling(&bytes[bom_length..]);
            if had_errors {
                debug_log!("  Encoding errors detected in file: {}", path.display());
            }

            (
                Rope::from_str(&decoded),
                read_encoding,
                false,
                // 空檔視同新檔
                bom_length > 0 || (bytes.is_empty() && is_utf16(read_encoding)),
                had_errors,
            )
        } else {
            // 文件不存在，創建空緩衝區
            // 使用用戶指定編碼，否則使用系統默認編碼
            let encoding_to_use = encoding_config
                .read_encoding
                .unwrap_or_else(|| Self::get_system_ansi_encoding());

            crate::debug_log!("  File does not exist, creating new buffer");
            if encoding_config.read_encoding.is_some() {
                crate::debug_log!(
                    "  Using user-specified encoding: {}",
                    encoding_to_use.name()
                );
            } else {
                crate::debug_log!(
                    "  Using system default encoding: {}",
                    encoding_to_use.name()
                );
            }

            // 尚未存在的新檔：未編輯前不算修改，直接退出不需確認
            (
                Rope::new(),
                encoding_to_use,
                false,
                is_utf16(encoding_to_use),
                false,
            )
        };

        // 確定存檔編碼：指定的存檔編碼 > 實際讀取編碼（有 BOM 時可能不是指定的讀取編碼）
        let save_encoding = encoding_config.save_encoding.unwrap_or(detected_encoding);

        // Debug 模式：顯示存檔編碼選擇信息
        // if cfg!(debug_assertions) {
        debug_log!("  Using encoding: {}", save_encoding.name());
        // }

        Ok(Self {
            rope,
            file_path: Some(path.to_path_buf()),
            display_path: display_path_of(path),
            modified,
            history: History::default(),
            saved_id: 0,
            changed_from: None,
            read_encoding: detected_encoding,
            save_encoding,
            bom,
            lossy,
            disk,
        })
    }

    /// Whether decoding the file replaced invalid bytes with U+FFFD; saving would not restore them.
    pub fn is_lossy(&self) -> bool {
        self.lossy
    }

    /// Line ending used by this buffer: `"\r\n"` if the first line ends with CRLF, else `"\n"`.
    pub fn line_ending(&self) -> &'static str {
        let first = self.rope.line(0);
        let n = first.len_chars();
        if n >= 2 && first.char(n - 2) == '\r' && first.char(n - 1) == '\n' {
            "\r\n"
        } else {
            "\n"
        }
    }

    pub fn insert_char(&mut self, pos: usize, ch: char) {
        let pos = pos.min(self.rope.len_chars());

        // 記錄到歷史
        self.history.push(
            Action::Insert {
                pos,
                text: ch.to_string(),
            },
            self.saved_id,
        );

        self.mark_changed(pos);

        self.rope.insert_char(pos, ch);
        self.modified = true;
    }

    pub fn insert(&mut self, pos: usize, text: &str) {
        let pos = pos.min(self.rope.len_chars());

        // 記錄到歷史
        self.history.push(
            Action::Insert {
                pos,
                text: text.to_string(),
            },
            self.saved_id,
        );

        self.mark_changed(pos);

        self.rope.insert(pos, text);
        self.modified = true;
    }

    pub fn delete_char(&mut self, pos: usize) {
        if pos < self.rope.len_chars() {
            // 獲取要刪除的字符
            let deleted_char = self.rope.char(pos).to_string();

            // 記錄到歷史
            self.history.push(
                Action::Delete {
                    pos,
                    text: deleted_char,
                },
                self.saved_id,
            );

            self.mark_changed(pos);

            self.rope.remove(pos..pos + 1);
            self.modified = true;
        }
    }

    pub fn delete_range(&mut self, start: usize, end: usize) {
        if start < end && start < self.rope.len_chars() {
            let end = end.min(self.rope.len_chars());

            // 獲取要刪除的文本
            let deleted_text = self.rope.slice(start..end).to_string();

            // 記錄到歷史
            self.history.push(
                Action::DeleteRange {
                    start,
                    end,
                    text: deleted_text,
                },
                self.saved_id,
            );

            self.mark_changed(start);

            self.rope.remove(start..end);
            self.modified = true;
        }
    }

    pub fn delete_line(&mut self, row: usize) {
        if row < self.line_count() {
            let mut start = self.rope.line_to_char(row);
            let end = if row + 1 < self.line_count() {
                self.rope.line_to_char(row + 1)
            } else {
                self.rope.len_chars()
            };
            // 最後一行沒有換行符時，連同前一行的換行符一起刪除，否則會留下空行
            if row + 1 == self.line_count() && start < end && start > 0 {
                start -= 1;
                if start > 0 && self.rope.char(start - 1) == '\r' {
                    start -= 1;
                }
            }

            // 獲取要刪除的行
            let deleted_line = self.rope.slice(start..end).to_string();

            // 記錄到歷史
            self.history.push(
                Action::DeleteRange {
                    start,
                    end,
                    text: deleted_line,
                },
                self.saved_id,
            );

            self.mark_changed(start);

            self.rope.remove(start..end);
            self.modified = true;
        }
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line(&self, idx: usize) -> Option<RopeSlice<'_>> {
        if idx < self.line_count() {
            Some(self.rope.line(idx))
        } else {
            None
        }
    }

    pub fn line_to_char(&self, line_idx: usize) -> usize {
        self.rope.line_to_char(line_idx.min(self.line_count()))
    }

    pub fn char_to_line(&self, char_idx: usize) -> usize {
        self.rope.char_to_line(char_idx.min(self.rope.len_chars()))
    }

    pub fn save(&mut self) -> Result<()> {
        if let Some(path) = &self.file_path.clone() {
            crate::debug_log!("Saving file: {}", path.display());
            crate::debug_log!("  save_encoding: {}", self.save_encoding.name());

            let encoded = self.encode_contents()?;
            write_atomic(path, &encoded)?;
            self.modified = false;
            self.saved_id = self.history.top_id();
            self.lossy = false; // 檔案已改寫，不再與原位元組不一致
            self.disk = disk_stamp(path);
            self.display_path = display_path_of(path); // 新檔首次存檔後才能 canonicalize

            crate::debug_log!(
                "  File saved successfully with {} encoding",
                self.save_encoding.name()
            );

            Ok(())
        } else {
            anyhow::bail!("No file path set")
        }
    }

    /// 以存檔編碼編碼內容：UTF-16 手動編碼（encoding_rs 的 encode 會輸出 UTF-8），
    /// 保留原檔 BOM（轉存成 UTF-16 時加上，否則再開啟時認不出來），
    /// 遇到無法表示的字元則回傳錯誤而非寫入 `&#NNNN;`
    fn encode_contents(&self) -> Result<Vec<u8>> {
        let contents = self.rope.to_string();
        let enc = self.save_encoding;
        let write_bom = if enc == self.read_encoding {
            self.bom
        } else {
            is_utf16(enc)
        };
        let mut out = Vec::with_capacity(contents.len() + 3);
        if is_utf16(enc) {
            let le = enc == encoding_rs::UTF_16LE;
            let units = write_bom
                .then_some(0xFEFF)
                .into_iter()
                .chain(contents.encode_utf16());
            for unit in units {
                out.extend_from_slice(&if le {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            return Ok(out);
        }
        if write_bom && enc == encoding_rs::UTF_8 {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        let (encoded, _, had_errors) = enc.encode(&contents);
        if had_errors {
            // 找出第一個無法表示的字元，回報給使用者
            let bad = contents
                .chars()
                .find(|c| enc.encode(c.encode_utf8(&mut [0; 4])).2)
                .unwrap_or('?');
            anyhow::bail!(
                "'{}' (U+{:04X}) can't be saved as {}",
                bad,
                bad as u32,
                enc.name()
            );
        }
        out.extend_from_slice(&encoded);
        Ok(out)
    }

    pub fn save_to(&mut self, path: &Path) -> Result<()> {
        let encoded = self.encode_contents()?;
        write_atomic(path, &encoded)?;
        self.modified = false;
        self.saved_id = self.history.top_id();
        self.file_path = Some(path.to_path_buf());
        self.display_path = display_path_of(path);
        self.disk = disk_stamp(path);
        Ok(())
    }

    /// Whether the file was changed, created or deleted by someone else since it was loaded or saved.
    pub fn changed_on_disk(&self) -> bool {
        self.file_path
            .as_deref()
            .is_some_and(|path| disk_stamp(path) != self.disk)
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn file_path(&self) -> Option<&Path> {
        self.file_path.as_deref()
    }

    pub fn file_name(&self) -> String {
        self.file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("[No Name]")
            .to_string()
    }

    /// 返回顯示用的完整檔案路徑（絕對路徑；載入與存檔時計算）
    pub fn file_display_path(&self) -> &str {
        &self.display_path
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn get_line_content(&self, line_idx: usize) -> String {
        if let Some(line) = self.line(line_idx) {
            line.to_string()
        } else {
            String::new()
        }
    }

    /// 獲取完整行內容（包括尾部空格和換行符）
    pub fn get_line_full(&self, line_idx: usize) -> String {
        let line_start = self.line_to_char(line_idx);
        let line_end = if line_idx + 1 < self.line_count() {
            self.line_to_char(line_idx + 1)
        } else {
            self.rope.len_chars()
        };
        self.rope.slice(line_start..line_end).to_string()
    }

    /// First row changed since the previous call, if any; resets the marker.
    ///
    /// Caches keyed by row (syntax highlighting) invalidate from this row.
    pub fn take_changed_from(&mut self) -> Option<usize> {
        self.changed_from.take()
    }

    // 記錄最早被修改的行（在修改 rope 之前呼叫）
    fn mark_changed(&mut self, pos: usize) {
        let row = self.rope.char_to_line(pos.min(self.rope.len_chars()));
        self.changed_from = Some(self.changed_from.map_or(row, |r| r.min(row)));
    }

    /// Start an undo group: edits until `end_group` undo and redo as one step.
    pub fn begin_group(&mut self) {
        self.history.begin_group();
    }

    pub fn end_group(&mut self) {
        self.history.end_group();
    }

    // 撤銷/重做方法：一次處理整個群組，回傳游標應在的位置
    pub fn undo(&mut self) -> Option<usize> {
        let group = self.history.undo()?;
        let mut first_pos = usize::MAX;
        // 反向還原群組內的動作
        for action in group.actions.into_iter().rev() {
            let pos = match action {
                // 撤銷插入 = 刪除
                Action::Insert { pos, text } => {
                    self.mark_changed(pos);
                    self.rope.remove(pos..pos + text.chars().count());
                    pos
                }
                // 撤銷刪除 = 插入
                Action::Delete { pos, text } => {
                    self.mark_changed(pos);
                    self.rope.insert(pos, &text);
                    pos
                }
                Action::DeleteRange { start, text, .. } => {
                    self.mark_changed(start);
                    self.rope.insert(start, &text);
                    start
                }
            };
            first_pos = first_pos.min(pos);
        }
        // 回到存檔點時清除 [modified]
        self.modified = self.history.top_id() != self.saved_id;
        // 游標移到群組中最前面的變更位置（多行命令可能由下往上編輯）
        Some(first_pos)
    }

    pub fn redo(&mut self) -> Option<usize> {
        let group = self.history.redo()?;
        let mut result_pos = 0;
        for action in group.actions {
            result_pos = match action {
                Action::Insert { pos, text } => {
                    self.mark_changed(pos);
                    self.rope.insert(pos, &text);
                    pos + text.chars().count()
                }
                Action::Delete { pos, text } => {
                    self.mark_changed(pos);
                    self.rope.remove(pos..pos + text.chars().count());
                    pos
                }
                Action::DeleteRange { start, end, .. } => {
                    self.mark_changed(start);
                    self.rope.remove(start..end);
                    start
                }
            };
        }
        self.modified = self.history.top_id() != self.saved_id;
        Some(result_pos)
    }

    // 設置讀取編碼
    pub fn set_read_encoding(&mut self, encoding: &'static encoding_rs::Encoding) {
        self.read_encoding = encoding;
    }

    /// 設置存檔編碼
    pub fn set_save_encoding(&mut self, encoding: &'static encoding_rs::Encoding) {
        self.save_encoding = encoding;
        // 設置編碼後標記為已修改，因為編碼改變了
        self.modified = true;
    }

    // 獲取存檔編碼
    pub fn save_encoding(&self) -> &'static encoding_rs::Encoding {
        self.save_encoding
    }

    /// Encoding the file was decoded with.
    pub fn read_encoding(&self) -> &'static encoding_rs::Encoding {
        self.read_encoding
    }

    /// 使用指定編碼重新載入檔案；有 BOM 時以 BOM 為準（見 `read_encoding`）
    pub fn reload_with_encoding(&mut self, encoding: &'static encoding_rs::Encoding) -> Result<()> {
        if let Some(path) = &self.file_path.clone() {
            let encoding_config = EncodingConfig {
                read_encoding: Some(encoding),
                save_encoding: None,
            };
            let new_buffer = Self::from_file_with_encoding(path, &encoding_config)?;
            // 路徑不存在時會得到空緩衝區：不可用它取代現有內容
            if new_buffer.disk.is_none() {
                anyhow::bail!("File no longer exists on disk");
            }

            // 重置內容但保留檔案路徑
            self.rope = new_buffer.rope;
            self.changed_from = Some(0);
            self.read_encoding = new_buffer.read_encoding;
            self.save_encoding = new_buffer.save_encoding;
            self.bom = new_buffer.bom;
            self.lossy = new_buffer.lossy;
            self.disk = new_buffer.disk;
            self.modified = false;
            self.history.clear(); // 清除 undo/redo 歷史
            self.saved_id = 0;

            Ok(())
        } else {
            anyhow::bail!("No file to reload")
        }
    }

    /// 為新建檔案設定編碼（無需重新載入）
    pub fn change_encoding(&mut self, encoding: &'static encoding_rs::Encoding) {
        self.read_encoding = encoding;
        self.save_encoding = encoding;
        self.bom = is_utf16(encoding);
        // 不標記為已修改，因為只是改變未來的編碼設定
    }

    /// 磁碟上沒有對應的檔案，且從未載入或存檔過（未命名或尚未建立的新檔）
    pub fn is_new_file(&self) -> bool {
        self.disk.is_none() && !self.file_path.as_deref().is_some_and(Path::exists)
    }
}

impl Default for RopeBuffer {
    fn default() -> Self {
        Self::new()
    }
}

fn is_utf16(encoding: &'static encoding_rs::Encoding) -> bool {
    encoding == encoding_rs::UTF_16LE || encoding == encoding_rs::UTF_16BE
}

/// 原子寫檔：先寫入同目錄的暫存檔並 fsync，再 rename 覆蓋目標。
/// 符號連結寫入其指向的檔案；保留原檔權限、擁有者與群組；唯讀檔案維持拒絕寫入。
/// 無法建立暫存檔、還原擁有者或 rename 時才原地寫入（中途當機可能留下不完整的檔案）。
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    // 符號連結：改寫連結目標，保留連結本身
    let target = match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path)
            .with_context(|| format!("Failed to resolve symlink: {}", path.display()))?,
        _ => path.to_path_buf(),
    };
    let existing = fs::metadata(&target).ok();
    if existing
        .as_ref()
        .is_some_and(|m| m.permissions().readonly())
    {
        anyhow::bail!("File is read-only: {}", target.display());
    }

    let (mut file, temp) = match create_temp(temp_names(&target), existing.is_some()) {
        Err(e) if existing.is_some() && e.downcast_ref().is_some_and(is_refused) => {
            return write_in_place(&target, bytes);
        }
        created => created?,
    };
    // Ok(false)：無法取代原檔，改為原地寫入
    let replaced = (|| -> Result<bool> {
        // 先還原擁有者再設權限：chown 會清掉 setuid/setgid
        #[cfg(unix)]
        if let Some(meta) = &existing {
            use std::os::unix::fs::{fchown, MetadataExt};
            let temp_meta = file.metadata()?;
            if (temp_meta.uid(), temp_meta.gid()) != (meta.uid(), meta.gid())
                && fchown(&file, Some(meta.uid()), Some(meta.gid())).is_err()
            {
                return Ok(false);
            }
        }
        file.write_all(bytes)?;
        if let Some(meta) = &existing {
            file.set_permissions(meta.permissions())?;
        }
        file.sync_all()?;
        match fs::rename(&temp, &target) {
            Err(e) if existing.is_some() && is_refused(&e) => Ok(false),
            renamed => Ok(renamed.map(|()| true)?),
        }
    })();
    if !matches!(replaced, Ok(true)) {
        // 移除自己建立的暫存檔，原檔不受影響
        let _ = fs::remove_file(&temp);
    }
    if !replaced? {
        write_in_place(&target, bytes)?;
    }
    Ok(())
}

/// 系統不允許建立暫存檔或取代目標（唯讀目錄、sticky 目錄、單檔掛載）；磁碟滿等錯誤不算
fn is_refused(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{PermissionDenied, ResourceBusy};
    matches!(e.kind(), PermissionDenied | ResourceBusy)
}

fn write_in_place(target: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(target)
        .map_err(|e| anyhow::anyhow!("Can't write {}: {e}", target.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.set_len(bytes.len() as u64))
        .and_then(|()| file.sync_all())
        .map_err(|e| anyhow::anyhow!("{e}. The file on disk may be incomplete"))
}

/// Temp file names beside `target`, each with a random part.
fn temp_names(target: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    use std::hash::{BuildHasher, Hasher, RandomState};

    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::iter::repeat_with(move || {
        let random = RandomState::new().build_hasher().finish() as u32;
        target.with_file_name(format!(".{name}.wedi-{random:08x}.tmp"))
    })
    .take(16)
}

/// Create the first name that does not exist yet.
///
/// Never opens an existing path: one planted as a symlink would redirect the save.
/// `private`: owner-only until the caller copies the permissions of the file being replaced.
fn create_temp(names: impl Iterator<Item = PathBuf>, private: bool) -> Result<(fs::File, PathBuf)> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;

    for temp in names {
        match options.open(&temp) {
            Ok(file) => return Ok((file, temp)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("Failed to create temp file: {}", temp.display()))
            }
        }
    }
    anyhow::bail!("Failed to create temp file: every name tried already exists")
}

fn disk_stamp(path: &Path) -> DiskStamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// 顯示用路徑：優先 canonicalize 取得標準絕對路徑，失敗（檔案尚不存在）則用原路徑
fn display_path_of(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_utf8_file_detection() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_utf8.txt");

        // 創建 UTF-8 文件（無 BOM）
        fs::write(&file_path, "Hello, 世界!").unwrap();

        let buffer = RopeBuffer::from_file_with_encoding(
            &file_path,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: None,
            },
        )
        .unwrap();
        assert_eq!(buffer.save_encoding().name(), "UTF-8");
    }

    #[test]
    fn test_utf8_bom_detection() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_utf8_bom.txt");

        // 創建 UTF-8 文件（有 BOM）
        let mut content = vec![0xEF, 0xBB, 0xBF];
        content.extend_from_slice("Hello, 世界!".as_bytes());
        fs::write(&file_path, content).unwrap();

        let buffer = RopeBuffer::from_file_with_encoding(
            &file_path,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: None,
            },
        )
        .unwrap();
        assert_eq!(buffer.save_encoding().name(), "UTF-8");
    }

    #[test]
    fn test_utf16le_bom_detection() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_utf16le.txt");

        // 創建 UTF-16LE 文件（有 BOM）
        let mut content = vec![0xFF, 0xFE]; // UTF-16LE BOM
        let utf16_bytes: Vec<u8> = "Hello"
            .encode_utf16()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        content.extend_from_slice(&utf16_bytes);
        fs::write(&file_path, content).unwrap();

        let buffer = RopeBuffer::from_file_with_encoding(
            &file_path,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: None,
            },
        )
        .unwrap();
        assert_eq!(buffer.save_encoding().name(), "UTF-16LE");
    }

    #[test]
    fn test_gbk_encoding_save() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_gbk.txt");

        // 創建 buffer 並設置 GBK 編碼
        let mut buffer = RopeBuffer::new();
        buffer.set_save_encoding(encoding_rs::GBK);
        buffer.insert(0, "Hello, 世界!");

        // 保存文件
        buffer.save_to(&file_path).unwrap();

        // 讀取文件內容，應該是 GBK 編碼
        let saved_bytes = fs::read(&file_path).unwrap();
        let (decoded, _, _) = encoding_rs::GBK.decode(&saved_bytes);
        assert_eq!(decoded, "Hello, 世界!");
    }

    /// 以指定的讀取／存檔編碼開啟內容為 `bytes` 的檔案
    fn open_bytes(
        dir: &TempDir,
        bytes: &[u8],
        read_encoding: Option<&'static encoding_rs::Encoding>,
        save_encoding: Option<&'static encoding_rs::Encoding>,
    ) -> RopeBuffer {
        let path = dir.path().join("enc.txt");
        fs::write(&path, bytes).unwrap();
        let config = EncodingConfig {
            read_encoding,
            save_encoding,
        };
        RopeBuffer::from_file_with_encoding(&path, &config).unwrap()
    }

    fn saved_bytes(buffer: &mut RopeBuffer) -> Vec<u8> {
        buffer.save().unwrap();
        fs::read(buffer.file_path().unwrap()).unwrap()
    }

    #[test]
    fn test_explicit_encoding_wins_over_utf8_detection() {
        // B39：內容剛好是合法 UTF-8 時，指定的編碼曾被忽略，存檔卻仍用它
        let dir = TempDir::new().unwrap();
        for (enc, bytes) in [
            (encoding_rs::UTF_16LE, &b"h\0i\0\n\0"[..]),
            (encoding_rs::UTF_16BE, &b"\0h\0i\0\n"[..]),
        ] {
            let mut buffer = open_bytes(&dir, bytes, Some(enc), None);
            assert_eq!(buffer.rope.to_string(), "hi\n");
            assert_eq!(buffer.save_encoding(), enc);
            // 原檔沒有 BOM：維持原樣
            assert_eq!(saved_bytes(&mut buffer), bytes);
        }
        let jis = b"\x1b$B$\"\x1b(B\n";
        let mut buffer = open_bytes(&dir, jis, Some(encoding_rs::ISO_2022_JP), None);
        assert_eq!(buffer.rope.to_string(), "あ\n");
        assert_eq!(saved_bytes(&mut buffer), jis);

        // UTF-8 檔指定 GBK：依指定顯示，未編輯就存檔時位元組不變
        let utf8 = "Hello, 世界!".as_bytes();
        let mut buffer = open_bytes(&dir, utf8, Some(encoding_rs::GBK), None);
        assert_eq!(buffer.read_encoding(), encoding_rs::GBK);
        assert_ne!(buffer.rope.to_string(), "Hello, 世界!");
        assert_eq!(saved_bytes(&mut buffer), utf8);
        // 未指定時仍偵測 UTF-8；只指定存檔編碼則是轉換
        let mut buffer = open_bytes(&dir, "中\n".as_bytes(), None, Some(encoding_rs::GBK));
        assert_eq!(buffer.rope.to_string(), "中\n");
        assert_eq!(saved_bytes(&mut buffer), b"\xd6\xd0\n");
    }

    #[test]
    fn test_bom_wins_and_is_not_converted_silently() {
        // B39：BOM 優先於指定的編碼；存檔沿用實際讀取的編碼，除非另外指定
        let dir = TempDir::new().unwrap();
        let bytes = b"\xff\xfe\x2d\x4e\n\0";
        let gbk = Some(encoding_rs::GBK);
        let mut buffer = open_bytes(&dir, bytes, gbk, None);
        assert_eq!(buffer.rope.to_string(), "中\n");
        assert_eq!(saved_bytes(&mut buffer), bytes);
        let mut buffer = open_bytes(&dir, bytes, gbk, gbk);
        assert_eq!(saved_bytes(&mut buffer), b"\xd6\xd0\n");
        // 檔首連續兩個 BOM：第二個屬於內容
        let double = b"\xff\xfe\xff\xfea\0";
        assert_eq!(
            saved_bytes(&mut open_bytes(&dir, double, None, None)),
            double
        );
    }

    #[test]
    fn test_new_utf16_content_gets_a_bom() {
        // B39：wedi 自己存出的 UTF-16 檔曾沒有 BOM，再開啟時讀不回來
        let dir = TempDir::new().unwrap();
        let le = Some(encoding_rs::UTF_16LE);
        let with_bom = b"\xff\xfeh\0i\0";
        // 轉換既有檔案，重複存檔結果相同
        let mut buffer = open_bytes(&dir, b"hi", None, le);
        assert_eq!(saved_bytes(&mut buffer), with_bom);
        assert_eq!(saved_bytes(&mut buffer), with_bom);
        // 空檔
        for (read, save) in [(le, None), (None, le), (le, le)] {
            let mut buffer = open_bytes(&dir, b"", read, save);
            buffer.insert(0, "hi");
            assert_eq!(saved_bytes(&mut buffer), with_bom);
        }
        // 尚未存在的檔案：命令列指定，或開啟後才改編碼
        for (i, read) in [le, None].into_iter().enumerate() {
            let config = EncodingConfig {
                read_encoding: read,
                save_encoding: None,
            };
            let path = dir.path().join(format!("new{i}.txt"));
            let mut buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
            buffer.change_encoding(encoding_rs::UTF_16LE);
            buffer.insert(0, "hi");
            assert_eq!(saved_bytes(&mut buffer), with_bom);
        }
        // 改回 UTF-8 的新檔不帶 BOM
        let config = EncodingConfig {
            read_encoding: le,
            save_encoding: None,
        };
        let path = dir.path().join("back.txt");
        let mut buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
        buffer.change_encoding(encoding_rs::UTF_8);
        buffer.insert(0, "hi");
        assert_eq!(saved_bytes(&mut buffer), b"hi");
    }

    #[test]
    fn test_ansi_encoding_save() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_ansi.txt");

        // 創建 buffer 並設置 ANSI (Windows-1252) 編碼
        let mut buffer = RopeBuffer::new();
        buffer.set_save_encoding(encoding_rs::WINDOWS_1252);
        buffer.insert(0, "Hello, world! ©");

        // 保存文件
        buffer.save_to(&file_path).unwrap();

        // 讀取文件內容，應該是 Windows-1252 編碼
        let saved_bytes = fs::read(&file_path).unwrap();
        let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(&saved_bytes);
        assert_eq!(decoded, "Hello, world! ©");
    }

    #[test]
    fn test_big5_encoding_save() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test_big5.txt");

        // 獲取 Big5 編碼
        let big5_encoding = encoding_rs::Encoding::for_label(b"big5").unwrap();

        // 創建 buffer 並設置 Big5 編碼
        let mut buffer = RopeBuffer::new();
        buffer.set_save_encoding(big5_encoding);
        buffer.insert(0, "Hello, 世界!"); // 這裡會有一些字符無法用 Big5 表示

        // 保存文件
        buffer.save_to(&file_path).unwrap();

        // 讀取文件內容，應該是 Big5 編碼
        let saved_bytes = fs::read(&file_path).unwrap();
        let (decoded, _, _) = big5_encoding.decode(&saved_bytes);
        // 注意：Big5 無法表示簡體中文字符，所以會有替換字符
        assert!(decoded.contains("Hello"));
    }

    fn round_trip(bytes: &[u8]) -> Vec<u8> {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("rt.txt");
        fs::write(&path, bytes).unwrap();
        let mut buffer = RopeBuffer::from_file_with_encoding(
            &path,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: None,
            },
        )
        .unwrap();
        buffer.save().unwrap();
        fs::read(&path).unwrap()
    }

    #[test]
    fn test_unicode_files_round_trip_byte_identical() {
        // 稽核 P1/P2：UTF-16 曾被存成 UTF-8、BOM 曾被丟棄
        let utf16le = [0xFF, 0xFE, b'H', 0, b'i', 0, 0x2D, 0x4E, b'\n', 0];
        let utf16be = [0xFE, 0xFF, 0, b'H', 0, b'i', 0x4E, 0x2D, 0, b'\n'];
        let utf8_bom = b"\xEF\xBB\xBFhi \xE4\xB8\xAD\n";
        assert_eq!(round_trip(&utf16le), utf16le);
        assert_eq!(round_trip(&utf16be), utf16be);
        assert_eq!(round_trip(utf8_bom), utf8_bom);
    }

    #[test]
    fn test_control_chars_are_saved_unchanged() {
        // B25：控制字元只在顯示時替換，存檔內容不變
        let bytes = b"a\x1b]2;x\x07\x0cb\x7f\n";
        assert_eq!(round_trip(bytes), bytes);
    }

    #[test]
    fn test_only_lf_crlf_and_cr_end_a_line() {
        // B43：FF、VT、NEL、U+2028、U+2029 是行內字元；單獨的 CR 仍換行（舊 Mac 檔）
        let mut buffer = RopeBuffer::new();
        buffer.insert(0, "a\u{c}b\u{b}c\u{85}d\u{2028}e\u{2029}f\ng\r\nh\ri");
        assert_eq!(buffer.line_count(), 4);
        assert_eq!(buffer.get_line_full(3), "i");
    }

    #[test]
    fn test_unmappable_char_fails_save() {
        // 稽核 P3：GBK 無法表示的 emoji 曾被寫成 &#128512;
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("gbk.txt");
        fs::write(&path, b"ab").unwrap();
        let mut buffer = RopeBuffer::from_file_with_encoding(
            &path,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: Some(encoding_rs::GBK),
            },
        )
        .unwrap();
        buffer.insert(1, "😀");
        let err = buffer.save().unwrap_err().to_string();
        assert!(err.contains("U+1F600"), "{err}");
        assert_eq!(fs::read(&path).unwrap(), b"ab");
    }

    #[cfg(unix)]
    #[test]
    fn test_save_is_atomic_and_keeps_mode_and_symlink() {
        // 稽核 F6：fs::write 原地截斷；改為暫存檔 + rename
        use std::os::unix::fs::{symlink, PermissionsExt};
        let temp_dir = TempDir::new().unwrap();
        let real = temp_dir.path().join("real.sh");
        let link = temp_dir.path().join("link.sh");
        fs::write(&real, "a\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o750)).unwrap();
        symlink(&real, &link).unwrap();

        let mut buffer = RopeBuffer::from_file_with_encoding(
            &link,
            &EncodingConfig {
                read_encoding: None,
                save_encoding: None,
            },
        )
        .unwrap();
        buffer.insert(0, "b");
        buffer.save().unwrap();

        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "ba\n");
        let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o750);
        // 不留暫存檔
        assert_eq!(fs::read_dir(temp_dir.path()).unwrap().count(), 2);

        // 唯讀檔案仍拒絕寫入
        fs::set_permissions(&real, fs::Permissions::from_mode(0o444)).unwrap();
        buffer.insert(0, "c");
        assert!(buffer.save().is_err());
        assert_eq!(fs::read_to_string(&real).unwrap(), "ba\n");
    }

    #[test]
    fn test_create_temp_never_opens_an_existing_path() {
        // B26：暫存檔名若已存在（可能是他人放的連結）必須跳過，不可寫入
        let dir = TempDir::new().unwrap();
        let taken = dir.path().join("taken");
        let free = dir.path().join("free");
        fs::write(&taken, "theirs").unwrap();
        let (_, temp) = create_temp([taken.clone(), free.clone()].into_iter(), true).unwrap();
        assert_eq!(temp, free);
        assert!(create_temp([taken.clone()].into_iter(), true).is_err());
        assert_eq!(fs::read_to_string(&taken).unwrap(), "theirs");
    }

    #[cfg(unix)]
    #[test]
    fn test_create_temp_skips_symlinks_and_is_private() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victim");
        let link = dir.path().join("link");
        let dangling = dir.path().join("dangling");
        let free = dir.path().join("free");
        fs::write(&victim, "theirs").unwrap();
        symlink(&victim, &link).unwrap();
        symlink(dir.path().join("nowhere"), &dangling).unwrap();
        let names = [link, dangling, free.clone()].into_iter();
        let (file, temp) = create_temp(names, true).unwrap();
        assert_eq!(temp, free);
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&victim).unwrap(), "theirs");
        assert!(!dir.path().join("nowhere").exists());
    }

    #[cfg(unix)]
    #[test]
    fn test_save_keeps_private_mode_and_new_files_get_the_default_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let secret = dir.path().join("secret");
        fs::write(&secret, "a").unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&secret, b"b").unwrap();
        assert_eq!(mode(&secret), 0o600);
        // 新檔沿用 umask 預設權限，與一般建立的檔案相同
        let (plain, new) = (dir.path().join("plain"), dir.path().join("new"));
        fs::write(&plain, "a").unwrap();
        write_atomic(&new, b"a").unwrap();
        assert_eq!(mode(&new), mode(&plain));
    }

    #[cfg(unix)]
    #[test]
    fn test_save_keeps_group() {
        // B40：rename 換上的新檔會變成使用者的預設群組
        use std::os::unix::fs::{chown, MetadataExt};
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("f");
        fs::write(&path, "a").unwrap();
        let before = fs::metadata(&path).unwrap();
        let ids = std::process::Command::new("id").arg("-G").output().unwrap();
        let ids = String::from_utf8(ids.stdout).unwrap();
        let mut groups = ids.split_whitespace().map(|g| g.parse::<u32>().unwrap());
        let Some(group) = groups.find(|&g| g != before.gid()) else {
            return; // 只屬於一個群組時無法測試
        };
        chown(&path, None, Some(group)).unwrap();
        write_atomic(&path, b"b").unwrap();
        let after = fs::metadata(&path).unwrap();
        assert_eq!((after.uid(), after.gid()), (before.uid(), group));
        assert_ne!(after.ino(), before.ino(), "仍應以 rename 取代");
    }

    #[cfg(unix)]
    #[test]
    fn test_save_in_read_only_directory_writes_in_place() {
        // B40：檔案可寫但目錄不可寫時，暫存檔建不起來
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("f");
        fs::write(&path, "a long line").unwrap();
        let inode = fs::metadata(&path).unwrap().ino();
        let set_mode = |mode| {
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o555);
        let saved = write_atomic(&path, b"short");
        let new_file = write_atomic(&dir.path().join("new"), b"x");
        set_mode(0o755);
        saved.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"short");
        assert_eq!(fs::metadata(&path).unwrap().ino(), inode);
        assert!(new_file.is_err());
    }

    #[test]
    fn test_display_path_refreshes_on_first_save() {
        // 稽核 F24：顯示路徑改為快取；新檔首次存檔後要換成 canonical 路徑
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("new.txt");
        let config = EncodingConfig {
            read_encoding: None,
            save_encoding: None,
        };
        let mut buffer = RopeBuffer::from_file_with_encoding(&path, &config).unwrap();
        assert_eq!(buffer.file_display_path(), path.to_string_lossy());
        buffer.insert(0, "x");
        buffer.save().unwrap();
        let canonical = path.canonicalize().unwrap();
        assert_eq!(buffer.file_display_path(), canonical.to_string_lossy());
    }

    #[test]
    fn test_delete_last_line_without_newline_leaves_no_empty_line() {
        // 稽核 F32：刪除沒有換行符的最後一行曾留下空行
        for (text, expected) in [("a\nb\nc", "a\nb"), ("a\r\nb\r\nc", "a\r\nb"), ("c", "")] {
            let mut buffer = RopeBuffer::new();
            buffer.insert(0, text);
            let last = buffer.line_count() - 1;
            buffer.delete_line(last);
            assert_eq!(buffer.rope.to_string(), expected);
            buffer.undo();
            assert_eq!(buffer.rope.to_string(), text);
        }
    }

    #[test]
    fn test_new_file_opens_unmodified() {
        // 稽核 F32：尚未存在的檔案開啟時不應標為已修改
        let temp_dir = TempDir::new().unwrap();
        let config = EncodingConfig {
            read_encoding: None,
            save_encoding: None,
        };
        let buffer =
            RopeBuffer::from_file_with_encoding(&temp_dir.path().join("new.txt"), &config).unwrap();
        assert!(!buffer.is_modified());
    }
}
