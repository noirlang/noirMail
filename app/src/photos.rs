//! Contact photos the user picks for a sender, kept only on this computer
//! (`$XDG_CONFIG_HOME/noirmail/contact-photos`, owner-only).
//!
//! The chosen file is copied, never linked: it is read once, checked to be a
//! raster image by its bytes, and written under a name derived from the
//! address, so neither the address nor the source path becomes a path.
//! Each copy gets a new name, so a replaced photo is never served stale from
//! the image cache.

use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use std::sync::Arc;

use gpui_kit::{App, Global, Image, ImageFormat};

const MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Default)]
pub struct Photos {
    /// Digest → (file, its bytes as an image).
    by_digest: HashMap<String, (PathBuf, Arc<Image>)>,
}

fn image(bytes: Vec<u8>) -> Option<Arc<Image>> {
    let format = match extension(&bytes)? {
        "png" => ImageFormat::Png,
        "jpg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        _ => ImageFormat::Bmp,
    };
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

impl Global for Photos {}

fn root() -> Option<PathBuf> {
    let dirs = noirmail_core::platform::dirs::AppDirs::discover().ok()?;
    Some(
        dirs.config
            .join(noirmail_core::platform::dirs::app_directory())
            .join("contact-photos"),
    )
}

/// A stable, path-safe name for an address (FNV-1a over its lower case).
fn digest(email: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in email.trim().to_lowercase().bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

pub fn init(cx: &mut App) {
    let mut photos = Photos::default();
    if let Some(dir) = root()
        && let Ok(entries) = fs::read_dir(&dir)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some((digest, _)) = name.split_once('-')
                && entry.file_type().is_ok_and(|t| t.is_file())
                && entry.metadata().is_ok_and(|m| m.len() <= MAX_BYTES)
                && let Ok(bytes) = fs::read(entry.path())
                && let Some(image) = image(bytes)
            {
                photos.by_digest.insert(digest.to_owned(), (entry.path(), image));
            }
        }
    }
    cx.set_global(photos);
}

pub fn photo(email: &str, cx: &App) -> Option<Arc<Image>> {
    if email.is_empty() {
        return None;
    }
    cx.try_global::<Photos>()?
        .by_digest
        .get(&digest(email))
        .map(|(_, image)| image.clone())
}

#[derive(Debug)]
pub enum PhotoError {
    TooLarge,
    NotAnImage,
    Unreadable,
    Unwritable,
}

/// Copies `source` in as the photo for `email`.
pub fn set(email: &str, source: &Path, cx: &mut App) -> Result<(), PhotoError> {
    let meta = fs::metadata(source).map_err(|_| PhotoError::Unreadable)?;
    if !meta.is_file() {
        return Err(PhotoError::Unreadable);
    }
    if meta.len() > MAX_BYTES {
        return Err(PhotoError::TooLarge);
    }
    let bytes = fs::read(source).map_err(|_| PhotoError::Unreadable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(PhotoError::TooLarge);
    }
    let ext = extension(&bytes).ok_or(PhotoError::NotAnImage)?;
    let decoded = image(bytes.clone()).ok_or(PhotoError::NotAnImage)?;
    let dir = root().ok_or(PhotoError::Unwritable)?;
    create_private_dir(&dir).map_err(|_| PhotoError::Unwritable)?;
    let key = digest(email);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let target = dir.join(format!("{key}-{stamp}.{ext}"));
    let tmp = dir.join(format!(".{key}-{stamp}.tmp"));
    let written = (|| -> std::io::Result<()> {
        let mut file = open_private(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
        return Err(PhotoError::Unwritable);
    }
    let photos = cx.default_global::<Photos>();
    if let Some((old, _)) = photos.by_digest.insert(key, (target, decoded)) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

pub fn remove(email: &str, cx: &mut App) {
    let photos = cx.default_global::<Photos>();
    if let Some((old, _)) = photos.by_digest.remove(&digest(email)) {
        let _ = fs::remove_file(old);
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)
}

#[cfg(unix)]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_ignores_case_and_space() {
        assert_eq!(digest(" A@Example.org "), digest("a@example.org"));
        assert_ne!(digest("a@example.org"), digest("b@example.org"));
        assert!(digest("../../etc/passwd").chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn only_raster_bytes_are_photos() {
        assert_eq!(extension(&[0x89, b'P', b'N', b'G', 0, 0]), Some("png"));
        assert_eq!(extension(b"<svg xmlns=..."), None);
        assert_eq!(extension(b"#!/bin/sh"), None);
    }
}
