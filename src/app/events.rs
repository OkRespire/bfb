use super::{App, HitTarget, Message, Mode, MouseTarget};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use futures::{FutureExt, StreamExt};
use ratatui::{DefaultTerminal, layout::Position};
impl App {
    /// Reads the crossterm events and updates the state of [`App`].
    pub async fn handle_crossterm_events(
        &mut self,
        terminal: &mut DefaultTerminal,
    ) -> color_eyre::Result<()> {
        let event = self.event_stream.next().fuse().await;
        match event {
            Some(Ok(evt)) => match evt {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    self.error = None;
                    let message = self.on_key_event(key);
                    let command = self.update(message);
                    self.handle_command(command, terminal).await?;
                }
                Event::Mouse(m) => {
                    let message = self.on_mouse_event(m);
                    let command = self.update(message);
                    self.handle_command(command, terminal).await?;
                }
                Event::Resize(_, _) => {}
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }

    /// Handles the key events and updates the state of [`App`].
    pub fn on_key_event(&mut self, key: KeyEvent) -> Option<Message> {
        match &mut self.mode {
            Mode::Browsing => match (key.modifiers, key.code) {
                (_, KeyCode::Char('q'))
                | (KeyModifiers::CONTROL, KeyCode::Char('c') | KeyCode::Char('C')) => {
                    Some(Message::Quit)
                }
                (_, KeyCode::Up | KeyCode::Char('k')) => Some(Message::MoveUp),
                (_, KeyCode::Down | KeyCode::Char('j')) => Some(Message::MoveDown),
                (_, KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right) => Some(Message::Open),
                (_, KeyCode::Backspace | KeyCode::Char('h') | KeyCode::Left) => {
                    Some(Message::GoParent)
                }
                (_, KeyCode::Char('d')) => Some(Message::RequestDelete { permanent: false }),
                (_, KeyCode::Char('D')) => Some(Message::RequestDelete { permanent: true }),
                (_, KeyCode::Char('r')) => {
                    let curr_file = match self.dir_view.get_curr_file() {
                        Some(f) => f,
                        None => return None,
                    };
                    Some(Message::RequestRename {
                        curr_file: curr_file.clone(),
                    })
                }
                (_, KeyCode::Char('.')) => Some(Message::ToggleHidden),
                (_, KeyCode::Char('a')) => Some(Message::RequestAdd),
                (_, KeyCode::Char('v')) => Some(Message::ToggleVisual),
                (_, KeyCode::Char('y')) => Some(Message::Yank),
                (_, KeyCode::Char('p')) => Some(Message::Paste),

                _ => None,
            },
            Mode::Delete { .. } => match (key.modifiers, key.code) {
                (_, KeyCode::Char('y')) => Some(Message::ConfirmDelete),
                (_, KeyCode::Char('n') | KeyCode::Esc) => Some(Message::DefaultMode),
                _ => None,
            },
            Mode::Rename { input } => match key.code {
                KeyCode::Char('/') => None,
                KeyCode::Left => {
                    input.move_left();
                    None
                }
                KeyCode::Right => {
                    input.move_right();
                    None
                }
                KeyCode::Char(c) => {
                    input.text.insert(input.cursor, c);
                    input.cursor += c.len_utf8();
                    None
                }
                KeyCode::Backspace => {
                    if input.cursor > 0 {
                        input.move_left();
                        input.text.remove(input.cursor);
                    }
                    None
                }
                KeyCode::Enter => {
                    // fire the actual rename, same two-step
                    // confirm-pattern as delete: Action::ConfirmRename
                    Some(Message::Rename)
                }
                KeyCode::Esc => Some(Message::DefaultMode),
                _ => None,
            },
            Mode::Visual => match key.code {
                KeyCode::Esc => Some(Message::DefaultMode),
                _ => None,
            },
            Mode::Add { input } => match key.code {
                KeyCode::Left => {
                    input.move_left();
                    None
                }
                KeyCode::Right => {
                    input.move_right();
                    None
                }
                KeyCode::Char(c) => {
                    input.text.insert(input.cursor, c);
                    input.cursor += c.len_utf8();
                    None
                }
                KeyCode::Backspace => {
                    if input.cursor > 0 {
                        input.move_left();
                        input.text.remove(input.cursor);
                    }
                    None
                }
                KeyCode::Enter => {
                    // fire the actual rename, same two-step
                    // confirm-pattern as delete: Action::ConfirmRename
                    Some(Message::Add)
                }
                KeyCode::Esc => Some(Message::DefaultMode),
                _ => None,
            },
            Mode::ContextMenu(cmv) => match (key.modifiers, key.code) {
                (_, KeyCode::Up | KeyCode::Char('k')) => Some(Message::MoveUp),
                (_, KeyCode::Down | KeyCode::Char('j')) => Some(Message::MoveDown),
                (_, KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right) => {
                    let curr_file = self.dir_view.get_curr_file();
                    cmv.selected_action(None, curr_file.cloned())
                }
                (_, KeyCode::Backspace | KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left) => {
                    Some(Message::DefaultMode)
                }
                _ => None,
            },
        }
    }

    pub fn on_mouse_event(&self, mouse: MouseEvent) -> Option<Message> {
        match &self.mode {
            Mode::Browsing => match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => match self.cursor_loc(mouse).target {
                    HitTarget::Row(idx) => {
                        if idx == self.dir_view.get_selected() {
                            return Some(Message::Open);
                        } else {
                            return Some(Message::SelectRow(idx));
                        }
                    }
                    HitTarget::OutOfBounds => return Some(Message::DefaultMode),
                    HitTarget::HeaderClick => return Some(Message::DefaultMode),
                    HitTarget::Empty => return Some(Message::DefaultMode),
                },
                MouseEventKind::Moved => {
                    let ht = self.cursor_loc(mouse).target;
                    return Some(Message::ChangeHover(ht));
                }

                MouseEventKind::Down(MouseButton::Right) => {
                    let ht = self.cursor_loc(mouse);
                    return Some(Message::ContextMenu(ht));
                }
                MouseEventKind::ScrollUp => return Some(Message::MoveUp),
                MouseEventKind::ScrollDown => return Some(Message::MoveDown),
                _ => return None,
            },
            Mode::ContextMenu(cmv) => match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => match self.cursor_loc(mouse).target {
                    HitTarget::Row(idx) => {
                        let curr_file = self.dir_view.get_curr_file();
                        return cmv.selected_action(Some(idx), curr_file.cloned());
                    }
                    HitTarget::OutOfBounds => return Some(Message::DefaultMode),
                    HitTarget::HeaderClick => return Some(Message::DefaultMode),
                    HitTarget::Empty => return Some(Message::DefaultMode),
                },

                MouseEventKind::Down(MouseButton::Right) => {
                    let ht = self.cursor_loc(mouse);
                    return Some(Message::ContextMenu(ht));
                }
                MouseEventKind::Moved => {
                    let ht = self.cursor_loc(mouse).target;
                    return Some(Message::ChangeHover(ht));
                }
                MouseEventKind::ScrollUp => return Some(Message::MoveUp),
                MouseEventKind::ScrollDown => return Some(Message::MoveDown),
                _ => return None,
            },
            _ => return None,
        }
    }

    /// Discovers where the cursor is using the area of the table/list and the offset provided by
    /// the state of the table or list for context menu and the main body of the file browser.
    fn cursor_loc(&self, mouse: MouseEvent) -> MouseTarget {
        let pos = Position::new(mouse.column, mouse.row);

        if let Mode::ContextMenu(cmv) = &self.mode {
            if !cmv.list_area.contains(pos) {
                return MouseTarget {
                    target: HitTarget::OutOfBounds,
                    pos,
                };
            }

            let row = match (mouse.row - cmv.list_area.y).checked_sub(1) {
                Some(row) => row,
                None => {
                    return MouseTarget {
                        target: HitTarget::Empty,
                        pos,
                    };
                }
            };

            let idx = row as usize + cmv.list_state.offset();
            let len = cmv.options.len();

            if idx >= len || row >= cmv.list_area.height.saturating_sub(1) {
                return MouseTarget {
                    target: HitTarget::Empty,
                    pos,
                };
            }

            return MouseTarget {
                target: HitTarget::Row(idx),
                pos,
            };
        }
        if !self.table_area.contains(pos) {
            return MouseTarget {
                target: HitTarget::OutOfBounds,
                pos,
            };
        }

        let row_in_table = match (mouse.row - self.table_area.y).checked_sub(1) {
            Some(e) => e,
            None => {
                return MouseTarget {
                    target: HitTarget::HeaderClick,
                    pos,
                };
            }
        };
        let idx = row_in_table as usize + self.table_state.offset();

        let len = self.dir_view.displayed().len();

        if idx >= len {
            return MouseTarget {
                target: HitTarget::Empty,
                pos,
            };
        }

        MouseTarget {
            target: HitTarget::Row(idx),
            pos,
        }
    }
}
