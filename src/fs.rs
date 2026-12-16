use std::{env, os::unix::fs::PermissionsExt, path::PathBuf, str::from_utf8, time::SystemTime};

use color_eyre::{Result, eyre::Context};
use tokio::{
    fs::{self, File, read_dir},
    io::AsyncReadExt,
    task,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryType {
    Directory,
    File,
    Symlink {
        is_dir: Option<bool>,
        path: PathBuf,
        parent: PathBuf,
    },
}

impl PartialOrd for EntryType {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EntryType {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            // Directories come before everything else
            (EntryType::Directory, EntryType::Directory) => std::cmp::Ordering::Equal,
            (EntryType::Directory, _) => std::cmp::Ordering::Less,
            (_, EntryType::Directory) => std::cmp::Ordering::Greater,

            // Files and symlinks have no hierarchy yet
            (EntryType::File, EntryType::File) => std::cmp::Ordering::Equal,
            (EntryType::Symlink { .. }, EntryType::Symlink { .. }) => std::cmp::Ordering::Equal,
            (EntryType::File, EntryType::Symlink { .. }) => std::cmp::Ordering::Equal,
            (EntryType::Symlink { .. }, EntryType::File) => std::cmp::Ordering::Equal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub ent_type: EntryType,
    pub permissions: u32,
}

impl std::fmt::Display for FileEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.ent_type {
            EntryType::Directory => write!(f, "\u{f07b} ")?,
            EntryType::File => write!(f, "\u{f15b} ")?,
            EntryType::Symlink { is_dir, .. } => match is_dir {
                Some(a) => {
                    if a {
                        write!(f, "\u{f482} ")?
                    } else {
                        write!(f, "\u{f481} ")?;
                    }
                }
                None => write!(f, "\u{f127} ")?,
            },
        }

        match &self.ent_type {
            EntryType::Directory | EntryType::File => write!(f, "{}", self.name)?,
            EntryType::Symlink { path, .. } => write!(f, "{} → {:#?} ", self.name, path)?,
        }

        Ok(())
    }
}

impl Ord for FileEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.ent_type
            .cmp(&other.ent_type)
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| self.path.cmp(&other.path))
    }
}
impl PartialOrd for FileEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl FileEntry {
    pub fn file_type(&self) -> Option<infer::Type> {
        if self.ent_type == EntryType::Directory {
            return None;
        }

        match infer::get_from_path(&self.path) {
            Ok(p) => match p {
                Some(p) => Some(p),
                None => return None,
            },
            Err(_) => return None,
        }
    }

    pub async fn edit_file(&self) -> Result<()> {
        let editor = env::var("EDITOR").unwrap_or_else(|_| "vi".to_string());
        tokio::process::Command::new(editor)
            .arg(&self.path)
            .status()
            .await?;
        Ok(())
    }

    /// Checks if the file is a text file by inspecting the first 4KB of the file.
    /// [`true`] => is text
    ///
    /// [`false`] => is binary
    ///
    /// # Returns
    /// - `Ok(true)` => if the file is empty, is a valid UTF-8 string, or the bytes are a
    /// valid UTF-8 string except that they end part-way through a character (like a 4-byte emoji).
    ///
    /// - `Ok(false)` => if the file contains a NUL (0x00) in the first 4096 bytes of the file or if the bytes contain an
    /// invalid UTF-8 byte.
    ///
    /// # Errors
    /// - If the file cannot be opened or read, it will return an [`Err`]
    ///
    /// # Limitation
    /// - Since the reading of the file is only 4096 bytes, a case can arise where the NUL character
    /// is beyond the taken bytes and return [`Ok(true)`]
    /// - **NOTE:** This has not been rigorously tested, so there may be more limitations than meets
    /// the eye
    #[warn(clippy::doc_lazy_continuation)]
    pub async fn is_text_file(&self) -> Result<bool> {
        let mut buf = Vec::new();
        let mut path_debug = "";
        let f = match &self.ent_type {
            EntryType::Directory => unreachable!(),
            EntryType::File => File::open(&self.path).await?,
            EntryType::Symlink { path, .. } => {
                path_debug = path.to_str().unwrap();
                File::open(path).await?
            }
        };
        let mut take = AsyncReadExt::take(f, 4096);
        take.read_to_end(&mut buf)
            .await
            .context(format!("Could not read file in {}", path_debug))?;

        if buf.is_empty() {
            return Ok(true);
        }

        if buf.contains(&0b0) {
            return Ok(false);
        }
        match from_utf8(&buf) {
            Ok(_) => Ok(true),
            Err(e) => match e.error_len() {
                Some(_) => Ok(false),
                None => Ok(true),
            },
        }
    }

    pub async fn delete(&self, permanent: bool) -> Result<()> {
        match self.ent_type {
            EntryType::Directory | EntryType::File | EntryType::Symlink { .. } if !permanent => {
                let path = self.path.clone();
                task::spawn_blocking(move || trash::delete(&path)).await??;
            }
            EntryType::Directory => {
                fs::remove_dir_all(&self.path).await?;
            }
            EntryType::File | EntryType::Symlink { .. } => {
                fs::remove_file(&self.path).await?;
            }
        }
        Ok(())
    }

    pub async fn rename(&self, name: String) -> Result<()> {
        let new_path = self.path.with_file_name(&name);
        fs::rename(&self.path, new_path).await?;
        Ok(())
    }

    pub fn permissions(&self) -> String {
        let mut s = String::with_capacity(9);
        for shift in [6, 3, 0] {
            s.push(if self.permissions & (0o4 << shift) != 0 {
                'r'
            } else {
                '-'
            });
            s.push(if self.permissions & (0o2 << shift) != 0 {
                'w'
            } else {
                '-'
            });
            s.push(if self.permissions & (0o1 << shift) != 0 {
                'x'
            } else {
                '-'
            });
        }

        s
    }
}

pub async fn get_files(cwd: &PathBuf) -> Result<Vec<FileEntry>> {
    let mut entries = read_dir(cwd)
        .await
        .context(format!("Could not read directory {:#?}", cwd))?;
    let mut files: Vec<FileEntry> = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        let entry_ft = entry.file_type().await?;
        let path = entry.path();
        let metadata = if entry_ft.is_symlink() {
            fs::symlink_metadata(&path).await?
        } else {
            fs::metadata(&path).await?
        };

        let permissions = metadata.permissions().mode() & 0o777;

        let ent_type = if entry_ft.is_dir() {
            EntryType::Directory
        } else if entry_ft.is_file() {
            EntryType::File
        } else {
            let sym_path = fs::read_link(&path)
                .await
                .context(format!("Could not resolve actual path of {:#?}", path))?;
            let is_dir = match fs::metadata(&sym_path).await {
                Ok(m) => Some(m.is_dir()),
                Err(_) => None,
            };
            tracing::debug!(?path, ?is_dir, "building symlink entry");
            EntryType::Symlink {
                is_dir,
                path: sym_path,
                parent: cwd.to_path_buf(),
            }
        };
        let size = match metadata.len() {
            0 => None,
            n => Some(n),
        };
        let modified = match metadata.modified() {
            Ok(m) => Some(m),
            Err(_) => None,
        };

        let fe = FileEntry {
            name,
            ent_type,
            path,
            permissions,
            size,
            modified,
        };
        files.push(fe)
    }

    Ok(files)
}

pub fn part_files(mut files: Vec<FileEntry>) -> (Vec<FileEntry>, Vec<FileEntry>) {
    files.sort();
    files.into_iter().partition(|x| x.name.starts_with('.'))
}
