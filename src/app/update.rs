use super::{App, Command, HitTarget, Input, Message, Mode};
use crate::contextmenu::ContextMenuView;

impl App {
    /// Handles application state transitions.
    ///
    /// Converts incoming messages into state changes and commands.
    /// Any returned command is passed to the command handler for execution.
    /// Commands represent operations that may involve asynchronous functions,
    /// such as filesystem modifications.
    pub fn update(&mut self, action: Option<Message>) -> Command {
        if let Some(a) = action {
            match a {
                Message::MoveUp => {
                    if let Mode::ContextMenu(cmv) = &mut self.mode {
                        cmv.move_up();
                    } else {
                        self.dir_view.move_up();
                        return Command::UpdatePreview;
                    }
                }
                Message::MoveDown => {
                    if let Mode::ContextMenu(cmv) = &mut self.mode {
                        cmv.move_down();
                    } else {
                        self.dir_view.move_down();
                        return Command::UpdatePreview;
                    }
                }
                Message::Open => {
                    self.mode = Mode::Browsing;

                    return Command::OpenSelected;
                }

                Message::GoParent => {
                    self.mode = Mode::Browsing;
                    return Command::GoParent;
                }
                Message::ToggleHidden => {
                    self.dir_view.is_hidden = !self.dir_view.is_hidden;
                }
                Message::Quit => {
                    self.quit();
                }
                Message::ConfirmDelete => {
                    let Mode::Delete { permanent } =
                        std::mem::replace(&mut self.mode, Mode::Browsing)
                    else {
                        return Command::None;
                    };
                    return Command::Delete { permanent };
                }
                Message::RequestDelete { permanent } => self.mode = Mode::Delete { permanent },
                Message::DefaultMode => self.mode = Mode::Browsing,
                Message::RequestRename { curr_file } => {
                    let input = Input {
                        text: curr_file.name.clone(),
                        cursor: curr_file.name.len(),
                    };
                    self.mode = Mode::Rename { input }
                }
                Message::ToggleVisual => self.mode = Mode::Visual,
                Message::Rename => {
                    let Mode::Rename { input } = std::mem::replace(&mut self.mode, Mode::Browsing)
                    else {
                        return Command::None;
                    };
                    return Command::Rename { input };
                }
                Message::Add => {
                    let Mode::Add { input } = std::mem::replace(&mut self.mode, Mode::Browsing)
                    else {
                        return Command::None;
                    };
                    return Command::Add { input };
                }
                Message::RequestAdd => {
                    self.mode = Mode::Add {
                        input: Input::default(),
                    }
                }
                Message::Yank => {
                    self.mode = Mode::Browsing;
                    return Command::Yank;
                }
                Message::Paste => {
                    self.mode = Mode::Browsing;
                    return Command::Paste;
                }
                Message::SelectRow(i) => {
                    if let Mode::ContextMenu(cmv) = &mut self.mode {
                        cmv.selected = i
                    } else {
                        self.dir_view.select(i);
                        return Command::UpdatePreview;
                    }
                }
                Message::ContextMenu(mt) => {
                    match mt.target {
                        HitTarget::Row(idx) => {
                            self.dir_view.select(idx);
                        }
                        _ => {}
                    }
                    let cmv = ContextMenuView::new(mt, self.dir_view.yanked.clone());
                    self.mode = Mode::ContextMenu(cmv);
                }
                Message::ChangeHover(ht) => match ht {
                    HitTarget::Row(idx) => {
                        if let Mode::ContextMenu(cmv) = &mut self.mode {
                            cmv.hover = Some(idx);
                        } else {
                            self.dir_view.hovered = Some(idx);
                        }
                    }
                    _ => {
                        if let Mode::ContextMenu(cmv) = &mut self.mode {
                            cmv.hover = None;
                        } else {
                            self.dir_view.hovered = None;
                        }
                    }
                },
                Message::PreviewLoaded {
                    request_id,
                    preview,
                } => {
                    if request_id == self.preview.request_id {
                        self.preview.content = Some(preview);
                    }
                }
            }
        }
        Command::None
    }

    /// Set running to false to quit the application.
    fn quit(&mut self) {
        self.running = false;
    }
}
