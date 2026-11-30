use std::path::{Path, PathBuf};

use crate::fs::{FileEntry, get_files};
use color_eyre::Result;

#[derive(Debug)]
pub enum Preview {
    Text(PathBuf),
    Image(PathBuf),
    Directory(Vec<FileEntry>),
    Unsupported,
}

#[derive(Default, Debug)]
pub struct PreviewState {
    pub content: Option<Preview>,
    // pub loading: bool,
    pub path: Option<PathBuf>,
    pub request_id: u64,
}
const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "avif", "heic", "heif",
    "apng", "tga", "qoi",
];
impl PreviewState {
    pub(crate) async fn new(curr_file_op: Option<&FileEntry>) -> Result<Self> {
        let file = match curr_file_op {
            Some(fe) => fe,
            None => return Ok(Self::default()),
        };
        let content = match file.ent_type {
            crate::fs::EntryType::Directory => {
                let files = get_files(&file.path).await?;
                Preview::Directory(files)
            }
            crate::fs::EntryType::File => {
                if is_image(&file.path) {
                    Preview::Image(file.path.clone())
                } else {
                    Preview::Text(file.path.clone())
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
                            Preview::Image(path.clone())
                        } else {
                            Preview::Text(path.clone())
                        }
                    }
                }
                None => Preview::Unsupported,
            },
        };

        Ok(Self {
            content: Some(content),
            // loading: todo!(),
            path: Some(file.path.clone()),
            request_id: 0,
        })
    }

    pub fn next_request_id(&mut self) -> u64 {
        self.request_id += 1;
        self.request_id
    }
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}
