mod app;
mod config;
mod contextmenu;
mod dirview;
mod error;
mod fs;
mod preview;
mod ui;

use std::io::stdout;

use color_eyre::Result;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
};
use ratatui_image::picker::Picker;
use tracing_appender::rolling;
use tracing_subscriber::{EnvFilter, fmt};

use crate::app::App;

use clap::Parser;

#[derive(Parser)]
#[command(version, about)]
struct Cli {}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    let _guard = init_logging();
    assert_send::<Picker>();
    tracing::info!("bfb starting up");

    let _cli = Cli::parse();
    let app = App::new().await?;
    let terminal = ratatui::init();
    execute!(stdout(), EnableMouseCapture)?;
    let result = app.run(terminal).await;
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn assert_send<T: Send>() {}
fn init_logging() -> tracing_appender::non_blocking::WorkerGuard {
    let file_appender = rolling::never(".", "bfb.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    fmt()
        .with_writer(non_blocking)
        .with_env_filter(EnvFilter::from_default_env())
        .with_ansi(false)
        .init();

    guard
}
