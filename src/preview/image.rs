use color_eyre::{
    Result,
    eyre::{ContextCompat, eyre},
};
use image::DynamicImage;
use lofty::{file::TaggedFileExt, picture::PictureType};
use std::{path::PathBuf, process::Stdio};
use tokio::{io::AsyncReadExt, process::Command};

/// Loads an image preview for the given file.
///
/// Supports image, video and audio files.
///
/// # Arguments
/// - `path` - Path for the file given.
/// - `k` - The kind of file provided, either Image, Video or Audio.
///
/// # Returns
/// - A resized `DynamicImage`
///
/// # Errors
/// - Returns an error if the image cannot be processed or FFmpeg fails.
pub async fn load_img(path: PathBuf, k: infer::Type) -> Result<DynamicImage> {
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
        infer::MatcherType::Video => generate_video_thumbnail(path, mult).await?,
        infer::MatcherType::Audio => {
            tokio::task::spawn_blocking(move || {
                let dyn_img = find_cover(path, mult)?;

                Ok::<_, color_eyre::Report>(dyn_img)
            })
            .await??
        }
        _ => unreachable!(),
    };

    Ok(img)
}

/// Extracts cover artwork from an audio file.
///
/// Prefers front-cover artwork and falls back to the first available picture.
/// Returns a blank placeholder if no valid artwork is available.
fn find_cover(path: PathBuf, mult: u32) -> Result<DynamicImage> {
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
            let mut d = image::load_from_memory(pic.data())
                .unwrap_or_else(|_| image::DynamicImage::new_rgb8(96 * mult, 96 * mult));
            d = d.resize(96 * mult, 96 * mult, image::imageops::FilterType::Nearest);
            d
        }
        None => image::DynamicImage::new_rgb8(96 * mult, 96 * mult),
    };

    Ok(dyn_img)
}

/// Generates a video thumbnail using FFmpeg.
///
/// Scales the extracted frame to fit within the preview dimensions
/// while preserving its aspect ratio.
async fn generate_video_thumbnail(path: PathBuf, mult: u32) -> Result<DynamicImage> {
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

    Ok(image::load_from_memory(&bytes)?)
}
