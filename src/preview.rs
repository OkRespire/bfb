use core::fmt;
use std::{fmt::Debug, fs, path::PathBuf, process::Stdio};

use crate::fs::{FileEntry, get_files};
use color_eyre::{
    Result,
    eyre::{ContextCompat, eyre},
};
use image::DynamicImage;
use lofty::{file::TaggedFileExt, picture::PictureType};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};
use tokio::{io::AsyncReadExt, process::Command};

lazy_static::lazy_static! {
    pub static ref SS: SyntaxSet = SyntaxSet::load_defaults_newlines();
    pub static ref TS: ThemeSet = ThemeSet::load_defaults();
}

pub enum Preview {
    Text(ratatui::text::Text<'static>),
    Image(StatefulProtocol),
    Binary,
    Directory(Vec<FileEntry>),
    Unsupported,
}

impl Debug for Preview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Preview::Text(s) => f.debug_tuple("Text").field(s).finish(),
            Preview::Image(_) => f.debug_tuple("Image").field(&"<image>").finish(),
            Preview::Binary => write!(f, "Binary"),
            Preview::Directory(files) => f.debug_tuple("Directory").field(files).finish(),
            Preview::Unsupported => write!(f, "Unsupported"),
        }
    }
}

#[derive(Debug)]
pub struct PreviewState {
    pub content: Option<Preview>,
    // pub loading: bool,
    pub request_id: u64,
    pub picker: Picker,
}

impl PreviewState {
    pub fn new() -> Result<Self> {
        Ok(Self {
            content: None,
            request_id: 0,
            picker: Picker::from_query_stdio()?,
        })
    }

    pub fn next_request_id(&mut self) -> u64 {
        self.request_id += 1;
        self.request_id
    }
}

async fn load_img(path: PathBuf, k: infer::Type) -> Result<DynamicImage> {
    let mult = 10;
    let img = match k.matcher_type() {
        infer::MatcherType::Image => {
            tokio::task::spawn_blocking(move || {
                let dyn_img = image::open(path)?;

                let dyn_img =
                    dyn_img.resize(96 * mult, 96 * mult, image::imageops::FilterType::Nearest);

                Ok::<_, color_eyre::Report>(dyn_img)
            })
            .await??
        }
        infer::MatcherType::Video => {
            let mut child = Command::new("ffmpeg")
                .arg("-i")
                .arg(path)
                .arg("-threads")
                .arg("1")
                .arg("-vf")
                .arg(format!(
                    "scale={}:{}:force_original_aspect_ratio=decrease",
                    96 * mult,
                    96 * mult
                ))
                .arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("image2pipe")
                .arg("-vcodec")
                .arg("mjpeg")
                .arg("pipe:1")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;

            let mut stdout = child.stdout.take().context("ffmpeg stdout not piped")?;

            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).await?;

            let status = child.wait().await?;
            if !status.success() {
                return Err(eyre!("ffmpeg failed"));
            }

            image::load_from_memory(&bytes)?
        }
        infer::MatcherType::Audio => {
            tokio::task::spawn_blocking(move || {
                let tagged_path = lofty::read_from_path(path)?;
                let tag = tagged_path
                    .primary_tag()
                    .unwrap_or_else(|| tagged_path.first_tag().unwrap());

                let pic = tag
                    .pictures()
                    .iter()
                    .find(|p| p.pic_type() == PictureType::CoverFront)
                    .or_else(|| tag.pictures().first());
                let dyn_img = match pic {
                    Some(pic) => {
                        let mut d = image::load_from_memory(pic.data()).unwrap_or_else(|_| {
                            image::DynamicImage::new_rgb8(96 * mult, 96 * mult)
                        });
                        d = d.resize(96 * mult, 96 * mult, image::imageops::FilterType::Nearest);
                        d
                    }
                    None => image::DynamicImage::new_rgb8(96 * mult, 96 * mult),
                };

                Ok::<_, color_eyre::Report>(dyn_img)
            })
            .await??
        }
        _ => unreachable!(),
    };

    Ok(img)
}

pub async fn new_prev(curr_file_op: Option<&FileEntry>, picker: Picker) -> Result<Preview> {
    let file = match curr_file_op {
        Some(fe) => fe,
        None => return Ok(Preview::Unsupported),
    };
    let kind = file.file_type();
    let content = match file.ent_type {
        crate::fs::EntryType::Directory => {
            let files = get_files(&file.path).await?;
            Preview::Directory(files)
        }
        crate::fs::EntryType::File => match_kind(kind, file, picker).await?,
        crate::fs::EntryType::Symlink {
            is_dir, ref path, ..
        } => match is_dir {
            Some(dir) => {
                if dir {
                    let files = get_files(path).await?;
                    Preview::Directory(files)
                } else {
                    match_kind(kind, file, picker).await?
                }
            }
            None => Preview::Unsupported,
        },
    };

    Ok(content)
}

async fn match_kind(
    kind: Option<infer::Type>,
    file: &FileEntry,
    picker: Picker,
) -> Result<Preview> {
    let prev = match kind {
        Some(k)
            if matches!(
                k.matcher_type(),
                infer::MatcherType::Video | infer::MatcherType::Image | infer::MatcherType::Audio
            ) =>
        {
            let dyn_img = load_img(file.path.clone(), k).await?;
            let img = picker.new_resize_protocol(dyn_img);
            Preview::Image(img)
        }
        _ if file.is_text_file().await? => {
            let file_contents = fs::read_to_string(&file.path)?;
            let highlighted_contents = syntax_highlight(file.path.clone(), file_contents)?;
            Preview::Text(highlighted_contents)
        }
        _ => Preview::Binary,
    };
    Ok(prev)
}

fn syntax_highlight<'a>(file_path: PathBuf, contents: String) -> Result<ratatui::text::Text<'a>> {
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
