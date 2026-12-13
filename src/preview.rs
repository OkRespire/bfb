use core::fmt;
use std::{
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
};

use crate::fs::{FileEntry, get_files};
use color_eyre::Result;
use image::DynamicImage;
use ratatui_image::{picker::Picker, protocol::StatefulProtocol};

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
    pub path: Option<PathBuf>,
    pub request_id: u64,
    pub picker: Picker,
}

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "avif", "heic", "heif",
    "apng", "tga", "qoi",
];
impl PreviewState {
    pub fn new() -> Result<Self> {
        Ok(Self {
            content: None,
            path: None,
            request_id: 0,
            picker: Picker::from_query_stdio().expect("Expected graphics capability "),
        })
    }
    pub async fn new_prev(&mut self, curr_file_op: Option<&FileEntry>) -> Result<()> {
        let start_request_id = self.next_request_id();
        let file = match curr_file_op {
            Some(fe) => fe,
            None => return Ok(()),
        };
        let content = match file.ent_type {
            crate::fs::EntryType::Directory => {
                let files = get_files(&file.path).await?;
                Preview::Directory(files)
            }
            crate::fs::EntryType::File => {
                if is_image(&file.path) {
                    let dyn_img = load_img(file.path.clone()).await?;
                    let img = self.picker.new_resize_protocol(dyn_img);
                    Preview::Image(img)
                } else if file.is_text_file().await? {
                    let file_contents = fs::read_to_string(&file.path)?;
                    Preview::Text(file_contents)
                } else {
                    Preview::Binary
                }
            }
            crate::fs::EntryType::Symlink {
                is_dir, ref path, ..
            } => match is_dir {
                Some(dir) => {
                    if dir {
                        let files = get_files(path).await?;
                        Preview::Directory(files)
                    } else {
                        if is_image(&path) {
                            let dyn_img = load_img(path.clone()).await?;
                            let img = self.picker.new_resize_protocol(dyn_img);
                            Preview::Image(img)
                        } else if file.is_text_file().await? {
                            let file_contents = fs::read_to_string(&path)?;
                            Preview::Text(file_contents)
                        } else {
                            Preview::Binary
                        }
                    }
                }
                None => Preview::Unsupported,
            },
        };

        if self.request_id != start_request_id {
            return Ok(());
        }

        self.content = Some(content);
        self.path = Some(file.path.clone());
        Ok(())
    }

    pub fn next_request_id(&mut self) -> u64 {
        self.request_id += 1;
        self.request_id
    }
}

async fn load_img(path: std::path::PathBuf) -> Result<DynamicImage> {
    let img = tokio::task::spawn_blocking(move || {
        let mult = 10;

        // ensures the image is upscaled to a readable size
        let dyn_img = image::open(path)?;
        let dyn_img = dyn_img.resize(96 * mult, 96 * mult, image::imageops::FilterType::Nearest);

        Ok::<_, image::ImageError>(dyn_img)
    })
    .await??;

    Ok(img)
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}
