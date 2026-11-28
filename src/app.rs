mod commands;
mod events;
mod update;

use std::{env, process::Stdio};

use color_eyre::Result;
use crossterm::{
    event::{
        DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyCode, KeyEvent,
        KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    DefaultTerminal,
    layout::{Position, Rect},
    widgets::TableState,
};

use crate::{
    config::Config,
    contextmenu::ContextMenuView,
    dirview::DirView,
    error::AppError,
    fs::{EntryType, FileEntry},
};

#[derive(Debug, Default)]
pub struct Input {
    pub text: String,
    pub cursor: usize,
}

impl Input {
    fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;

            while !self.text.is_char_boundary(self.cursor) {
                self.cursor -= 1;
            }
        }
    }

    fn move_right(&mut self) {
        if self.cursor < self.text.len() {
            self.cursor += 1;

            while !self.text.is_char_boundary(self.cursor) {
                self.cursor += 1;
            }
        }
    }
}

#[derive(Debug)]
pub enum HitTarget {
    Row(usize),
    OutOfBounds,
    HeaderClick,
    Empty,
}

#[derive(Debug)]
pub struct MouseTarget {
    pub target: HitTarget,
    pub pos: Position,
}

#[derive(Debug, Default)]
pub enum Mode {
    #[default]
    Browsing,
    Delete {
        permanent: bool,
    },
    Rename {
        input: Input,
    },
    Add {
        input: Input,
    },
    Visual,
    ContextMenu(ContextMenuView),
}

pub enum Message {
    MoveUp,
    MoveDown,
    Open,
    GoParent,
    ToggleHidden,
    Quit,
    DefaultMode,
    RequestDelete { permanent: bool },
    ConfirmDelete,
    RequestRename { curr_file: FileEntry },
    Rename,
    ToggleVisual,
    Add,
    RequestAdd,
    Yank,
    Paste,
    SelectRow(usize),
    ContextMenu(MouseTarget),
    ChangeHover(HitTarget),
}

pub enum Command {
    None,
    OpenSelected,
    GoParent,
    Delete { permanent: bool },
    Rename { input: Input },
    Add { input: Input },
    Yank,
    Paste,
}

#[derive(Debug, Default)]
pub struct App {
    /// Is the application running?
    pub running: bool,
    // Event stream.
    pub event_stream: EventStream,
    pub dir_view: DirView,
    pub error: Option<AppError>,
    pub config: Config,
    pub mode: Mode,
    pub table_state: TableState,
    pub table_area: Rect,
}

impl App {
    /// Construct a new instance of [`App`].
    pub async fn new() -> Result<Self> {
        let curr_dir = env::current_dir().unwrap();
        let dir_view = DirView::new(curr_dir).await?;
        Ok(Self {
            running: true,
            event_stream: EventStream::default(),
            config: Config::default(),
            dir_view,
            error: None,
            mode: Mode::default(),
            table_state: TableState::default(),
            table_area: Rect::default(),
        })
    }

    /// Run the application's main loop.
    pub async fn run(mut self, mut terminal: DefaultTerminal) -> color_eyre::Result<()> {
        self.running = true;
        while self.running {
            terminal.draw(|frame| self.draw(frame))?;
            self.handle_crossterm_events(&mut terminal).await?;
        }
        Ok(())
    }
}
