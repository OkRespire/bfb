use std::fmt;
use std::fmt::Debug;

use crate::{fs::FileEntry, preview::syntax::syntax_highlight};
use color_eyre::Result;
use ratatui_image::{picker::Picker, protocol::StatefulProtocol};
use syntect::{highlighting::ThemeSet, parsing::SyntaxSet};
use tokio::fs;
mod image;
use crate::fs::get_files;
mod syntax;

lazy_static::lazy_static! {
    pub static ref SS: SyntaxSet = SyntaxSet::load_defaults_newlines();
    pub static ref TS: ThemeSet = ThemeSet::load_defaults();
}

pub enum Preview {
    Text(ratatui::text::Text<'static>),
    Image(StatefulProtocol),
    Directory(Vec<FileEntry>),
    Unsupported,
}

impl Debug for Preview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Preview::Text(s) => f.debug_tuple("Text").field(s).finish(),
            Preview::Image(_) => f.debug_tuple("Image").field(&"<image>").finish(),
            Preview::Directory(files) => f.debug_tuple("Directory").field(files).finish(),
            Preview::Unsupported => write!(f, "Unsupported"),
        }
    }
}
/// Holds the current preview and the state required to manage preview requests.
#[derive(Debug)]
pub struct PreviewState {
    pub content: Option<Preview>,
    /// ID of the latest preview request.
    ///
    /// Used to prevent outdated preview results from replacing newer ones.
    pub request_id: u64,
    pub picker: Picker,
}

impl PreviewState {
    /// Creates a new preview state.
    ///
    /// # Errors
    /// Returns an error if the terminal image protocol cannot be detected.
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

/// Generates a preview for the currently selected file.
///
/// Supports directories, text files, images, audio files, and videos.
/// Files that cannot be previewed are represented as `Preview::Unsupported`.
///
/// # Arguments
/// - `curr_file_op` - Currently selected file entry, if it exists.
/// - `picker` - Image protocol picker used for image previews
///
/// # Returns
/// The generated preview
///
/// # Errors
/// Returns an error if reading the file, generating a thumbnail,
/// or processing its contents fails.
pub async fn new_prev(curr_file_op: Option<&FileEntry>, picker: Picker) -> Result<Preview> {
    let file = match curr_file_op {
        Some(fe) => fe,
        None => return Ok(Preview::Unsupported),
    };
    let kind = file.file_type();
    let content = match file.ent_type {
        crate::fs::EntryType::Directory => {
            let files = match get_files(&file.path).await {
                Ok(f) => f,
                Err(_) => return Ok(Preview::Unsupported),
            };
            Preview::Directory(files)
        }
        crate::fs::EntryType::File => match_kind(kind, file, picker).await?,
        crate::fs::EntryType::Symlink {
            is_dir, ref path, ..
        } => match is_dir {
            Some(dir) => {
                if dir {
                    let files = match get_files(&path).await {
                        Ok(f) => f,
                        Err(_) => return Ok(Preview::Unsupported),
                    };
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
            let dyn_img = match image::load_img(file.path.clone(), k).await {
                Ok(d) => d,
                Err(_) => return Ok(Preview::Unsupported),
            };
            let img = picker.new_resize_protocol(dyn_img);
            Preview::Image(img)
        }
        _ if file.is_text_file().await? => {
            let file_contents = match fs::read_to_string(&file.path).await {
                Ok(f) => f,
                Err(_) => return Ok(Preview::Unsupported),
            };
            let highlighted_contents = match syntax_highlight(file.path.clone(), file_contents) {
                Ok(f) => f,
                Err(_) => return Ok(Preview::Unsupported),
            };
            Preview::Text(highlighted_contents)
        }
        _ => Preview::Unsupported,
    };
    Ok(prev)
}
