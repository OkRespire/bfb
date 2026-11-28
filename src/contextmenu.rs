use ratatui::layout::Rect;
use ratatui::widgets::ListState;

use crate::app::{HitTarget, Message, MouseTarget};
use crate::fs::FileEntry;

#[derive(Debug, Clone)]
pub enum ContextAction {
    Open,
    Rename,
    Delete,
    PermaDelete,
    Copy,
    Paste,
    Add,
    Back,
}

#[derive(Debug, Default)]
pub struct ContextMenuOptions {
    pub back: bool,
    pub open: bool,
    pub rename: bool,
    pub delete: bool,
    pub p_delete: bool,
    pub copy: bool,
    pub paste: bool,
    pub add: bool,
}

impl ContextMenuOptions {
    pub fn visible_options(&self) -> Vec<(ContextAction, &'static str)> {
        let mut options = Vec::new();

        if self.back {
            options.push((ContextAction::Back, "Back"))
        }
        if self.open {
            options.push((ContextAction::Open, "Open"));
        }
        if self.rename {
            options.push((ContextAction::Rename, "Rename"));
        }
        if self.delete {
            options.push((ContextAction::Delete, "Move to Trash"));
        }
        if self.p_delete {
            options.push((ContextAction::PermaDelete, "Delete"));
        }
        if self.copy {
            options.push((ContextAction::Copy, "Copy"));
        }
        if self.paste {
            options.push((ContextAction::Paste, "Paste"));
        }
        if self.add {
            options.push((ContextAction::Add, "New File"));
        }

        options
    }

    pub fn len(&self) -> usize {
        self.visible_options().len()
    }

    fn is_empty(&self) -> bool {
        self.visible_options().is_empty()
    }
}

#[derive(Debug)]
pub struct ContextMenuView {
    pub mt: MouseTarget,
    pub selected: usize,
    pub hover: Option<usize>,
    pub options: ContextMenuOptions,
    pub list_state: ListState,
    pub list_area: Rect,
}

impl ContextMenuView {
    pub fn new(mt: MouseTarget, yanked: Option<FileEntry>) -> Self {
        let paste = yanked.is_some();
        let options = match mt.target {
            HitTarget::Row(_) => ContextMenuOptions {
                back: true,
                open: true,
                rename: true,
                delete: true,
                p_delete: true,
                copy: true,
                add: true,
                paste,
                ..Default::default()
            },
            HitTarget::Empty => ContextMenuOptions {
                back: true,
                paste,
                add: true,
                ..Default::default()
            },
            HitTarget::HeaderClick | HitTarget::OutOfBounds => ContextMenuOptions {
                back: true,
                ..Default::default()
            },
        };

        Self {
            mt,
            selected: 0,
            hover: None,
            options,
            list_state: ListState::default(),
            list_area: Rect::default(),
        }
    }
    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);

        tracing::debug!(?self.selected, "selected");
    }

    pub fn move_down(&mut self) {
        if self.options.is_empty() {
            return;
        }
        self.selected = (self.selected + 1).min(self.options.len() - 1);

        tracing::debug!(?self.selected, "selected");
    }
    pub fn selected_action(
        &self,
        idx: Option<usize>,
        curr_file: Option<FileEntry>,
    ) -> Option<Message> {
        let selected = idx.unwrap_or(self.selected);
        self.options
            .visible_options()
            .get(selected)
            .map(|(action, _)| match action {
                ContextAction::Back => Message::GoParent,
                ContextAction::Open => Message::Open,
                ContextAction::Rename => curr_file
                    .map(|file| Message::RequestRename { curr_file: file })
                    .unwrap(),
                ContextAction::Delete => Message::RequestDelete { permanent: false },
                ContextAction::PermaDelete => Message::RequestDelete { permanent: true },
                ContextAction::Copy => Message::Yank,
                ContextAction::Paste => Message::Paste,
                ContextAction::Add => Message::RequestAdd,
            })
    }
}
