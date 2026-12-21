use std::{process::Stdio, time::Duration};

use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::DefaultTerminal;

use color_eyre::{Result, eyre::Error};
use tokio_util::sync::CancellationToken;

use crate::{app::Message, error::AppError, fs::EntryType, preview::new_prev};

use super::{App, Command};

impl App {
    /// Handles the file either in the terminal by opening up a terminal text editor or a default
    /// app via xdg-open
    pub async fn handle_file(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let (f, is_txt) = self.dir_view.check_file().await?;
        if is_txt {
            disable_raw_mode()?;
            let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
            execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
            let res = f.edit_file().await;
            enable_raw_mode()?;
            execute!(terminal.backend_mut(), EnterAlternateScreen)?;

            execute!(terminal.backend_mut(), EnableMouseCapture)?;
            terminal.clear()?;
            // terminal is restored, so now it's safe to report the editor's failure
            if let Err(e) = res {
                self.error = Some(AppError::from_report(e, &f.path));
            }
        } else if let Err(e) = tokio::process::Command::new("xdg-open")
            .arg(&f.path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.error = Some(AppError::from_io(e, &f.path));
        }
        Ok(())
    }

    /// Executes commands produced by the application's update function
    ///
    /// Handles functions such as filesystem operations or opening files
    /// Updates application state with the results.
    pub async fn handle_command(
        &mut self,
        command: Command,
        terminal: &mut DefaultTerminal,
    ) -> Result<()> {
        match command {
            Command::None => {}
            Command::OpenSelected => {
                if let Some(e) = self.dir_view.get_entry_type().await {
                    match e {
                        EntryType::Directory => {
                            if let Err(e) = self.dir_view.open_dir().await {
                                self.error = Some(e);
                            };
                        }
                        EntryType::File => {
                            self.handle_file(terminal).await?;
                        }
                        EntryType::Symlink { is_dir, .. } => match is_dir {
                            Some(a) => {
                                if a {
                                    if let Err(e) = self.dir_view.open_dir().await {
                                        self.error = Some(e);
                                    };
                                } else {
                                    self.handle_file(terminal).await?;
                                }
                            }
                            None => return Ok(()),
                        },
                    }
                }
                self.update_preview().await;
            }
            Command::GoParent => {
                self.dir_view.go_parent().await?;

                self.update_preview().await;
            }
            Command::Delete { permanent: normal } => {
                if let Err(e) = self.dir_view.delete(normal).await {
                    self.error = Some(e)
                }
                self.dir_view.refresh().await?;
                self.update_preview().await;
            }
            Command::Rename { input } => self.dir_view.rename(input.text).await?,
            Command::Add { input } => {
                if let Err(e) = self.dir_view.add(input.text).await {
                    self.error = Some(e);
                }
            }
            Command::Yank => self.dir_view.copy(),
            Command::Paste => {
                if let Err(e) = self.dir_view.paste().await {
                    self.error = Some(e)
                }
                self.dir_view.refresh().await?;
                self.update_preview().await;
            }
            Command::UpdatePreview => {
                self.update_preview().await;
            }
        }

        Ok(())
    }

    async fn update_preview(&mut self) {
        let file = self.dir_view.get_curr_file().cloned();

        if let Some(token) = self.token.take() {
            token.cancel();
        }

        let token = CancellationToken::new();
        self.token = Some(token.clone());
        let tx = self.tx.clone();
        let picker = self.preview.picker.clone();
        let request_id = self.preview.next_request_id();

        tokio::spawn(async move {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    match new_prev(file.as_ref(), picker).await {
                               Ok(preview) => {
                                   let _ = tx.send(Message::PreviewLoaded {
                                       request_id,
                                       preview,
                                   }).await;
                               }
                               Err(e) => {
                                   tracing::error!("Preview generation failed: {e}");
                               }
                           }
                    Ok::<(),Error>(())
                },
                _ = token.cancelled() => Ok(()),
            }
        });
    }
}
