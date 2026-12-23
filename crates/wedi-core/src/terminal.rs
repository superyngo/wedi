use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEvent, KeyEventKind},
    execute,
    terminal::{self, ClearType},
};

use std::io;
use std::time::Duration;

/// 輸入事件類型：鍵盤事件或貼上事件
#[derive(Debug, Clone)]
pub enum InputEvent {
    /// 鍵盤按鍵事件
    Key(KeyEvent),
    /// 貼上事件（包含已正規化的文字）
    Paste(String),
    /// 終端視窗大小改變
    Resize,
}

pub struct Terminal {
    size: (u16, u16),
}

impl Terminal {
    pub fn new() -> Result<Self> {
        let size = terminal::size()?;
        Ok(Self { size })
    }

    /// Create a terminal handle with a fixed size, without querying the tty
    /// (for headless use such as tests).
    pub fn with_size(size: (u16, u16)) -> Self {
        Self { size }
    }

    pub fn enter_raw_mode() -> Result<()> {
        terminal::enable_raw_mode()?;
        execute!(
            io::stdout(),
            terminal::EnterAlternateScreen,
            EnableBracketedPaste
        )?;
        Ok(())
    }

    pub fn exit_raw_mode() -> Result<()> {
        execute!(
            io::stdout(),
            DisableBracketedPaste,
            terminal::LeaveAlternateScreen
        )?;
        terminal::disable_raw_mode()?;
        Ok(())
    }

    pub fn clear_screen() -> Result<()> {
        execute!(io::stdout(), terminal::Clear(ClearType::All))?;
        Ok(())
    }

    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    pub fn update_size(&mut self) -> Result<()> {
        self.size = terminal::size()?;
        Ok(())
    }

    /// 讀取輸入事件（支援 Bracketed Paste）
    ///
    /// 返回 `InputEvent`，區分鍵盤事件和貼上事件，並在貼上事件中攜帶完整文字。
    pub fn read_input() -> Result<InputEvent> {
        loop {
            if let Some(input) = Self::to_input(event::read()?) {
                return Ok(input);
            }
        }
    }

    /// Return the next input event if one is already waiting, without blocking.
    pub fn poll_input() -> Result<Option<InputEvent>> {
        // 略過放開按鍵等事件（Windows 每次按鍵都有），否則呼叫端會誤以為有輸入
        while event::poll(Duration::ZERO)? {
            if let Some(input) = Self::to_input(event::read()?) {
                return Ok(Some(input));
            }
        }
        Ok(None)
    }

    fn to_input(event: Event) -> Option<InputEvent> {
        match event {
            // 處理正常的 Press 和 Repeat 事件
            Event::Key(key_event)
                if matches!(key_event.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
            {
                Some(InputEvent::Key(key_event))
            }
            Event::Resize(_cols, _rows) => Some(InputEvent::Resize),
            // Bracketed Paste 事件
            // 正規化行尾符號：\r\n 和 \r 都轉換為 \n
            Event::Paste(text) => Some(InputEvent::Paste(
                text.replace("\r\n", "\n").replace('\r', "\n"),
            )),
            // 忽略其他事件
            _ => None,
        }
    }

    pub fn show_cursor() -> Result<()> {
        execute!(io::stdout(), cursor::Show)?;
        Ok(())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = Self::exit_raw_mode();
        let _ = Self::show_cursor();
    }
}
