use std::path::PathBuf;

use color_eyre::Result;
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use syntect::easy::HighlightLines;

use super::{SS, TS};

/// Syntax-highlights the contents of files using Syntect
///
/// Only the first 50 lines are highlighted. If the file's syntax
/// cannot be identified, plain-text highlighting is used.
///
/// # Arguments
/// - `file_path`- Path of the file.
/// - `contents` - Contents of the file.
///
/// # Returns
/// A `Text<'a>` containing the syntax-highlighted contents.
pub fn syntax_highlight<'a>(
    file_path: PathBuf,
    contents: String,
) -> Result<ratatui::text::Text<'a>> {
    let syntax = SS
        .find_syntax_for_file(file_path)?
        .unwrap_or_else(|| SS.find_syntax_plain_text());

    let mut h = HighlightLines::new(syntax, &TS.themes["base16-ocean.dark"]);

    let lines = contents
        .lines()
        .take(50)
        .map(|line| {
            let ranges = h.highlight_line(line, &SS).unwrap_or_default();

            let spans: Vec<Span<'static>> = ranges
                .into_iter()
                .map(|(style, text)| {
                    Span::styled(
                        text.to_owned(),
                        Style::default().fg(convert_syntect_color(style.foreground)),
                    )
                })
                .collect();

            Line::from(spans)
        })
        .collect::<Vec<_>>();

    Ok(ratatui::text::Text::from(lines))
}

fn convert_syntect_color(color: syntect::highlighting::Color) -> ratatui::style::Color {
    ratatui::style::Color::Rgb(color.r, color.g, color.b)
}
