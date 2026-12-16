use core::fmt;
use std::{
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

use crate::fs::{FileEntry, get_files};
use color_eyre::{
    Result,
    eyre::{ContextCompat, eyre},
};
use image::DynamicImage;
use ratatui_image::{picker::Picker, protocol::StatefulProtocol};
use tokio::{io::AsyncReadExt, process::Command};

pub enum Preview {
    Text(String),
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
    let clone_path = path.clone();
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
                .arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pix_fmt")
                .arg("rgb24")
                .arg("pipe:1")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;

            let mut stdout = child.stdout.take().context("ffmpeg stdout not piped")?;

            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).await?;

            let (w, h) = probe_w_h(clone_path).await?;
            let img_buf =
                image::RgbImage::from_raw(w, h, bytes).context("Image can not be created")?;
            let dyn_img = DynamicImage::ImageRgb8(img_buf);

            dyn_img.resize(96 * mult, 96 * mult, image::imageops::FilterType::Nearest)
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
                infer::MatcherType::Video | infer::MatcherType::Image
            ) =>
        {
            let dyn_img = load_img(file.path.clone(), k).await?;
            let img = picker.new_resize_protocol(dyn_img);
            Preview::Image(img)
        }
        _ if file.is_text_file().await? => {
            let file_contents = fs::read_to_string(&file.path)?;
            Preview::Text(file_contents)
        }
        _ => Preview::Binary,
    };
    Ok(prev)
}

async fn probe_w_h(path: PathBuf) -> Result<(u32, u32)> {
    let cmd = Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-select_streams")
        .arg("v:0")
        .arg("-show_entries")
        .arg("stream=width,height")
        .arg("-of")
        .arg("csv=s=x:p=0")
        .arg(path)
        .output()
        .await?;

    let output = String::from_utf8_lossy(&cmd.stdout);
    let (w, h) = output
        .trim()
        .split_once("x")
        .context("invalid dimenstions")?;

    Ok((w.parse()?, h.parse()?))
}
