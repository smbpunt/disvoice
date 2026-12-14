//! Loading of a file attached to a draft (F235, F239): read from the disk
//! or taken from the clipboard, then prepared. Blocking: called outside
//! the async tasks. A file that is not an image is never read here, only
//! measured: the upload reads it from the disk.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use disvoice_protocol::{FileName, FileSize, GifName, MAX_NAME_CHARS};
use sha2::{Digest, Sha256};

use super::encode::Conversion;
use super::name::upload_name;
use super::picture::{ImageRefusal, Prepared, Preview, prepare, sniff};
use super::transfer::Content;

/// Largest image file read to be prepared, in bytes; a larger one is
/// refused, never sent with its metadata.
pub(crate) const MAX_IMAGE_READ_BYTES: u64 = 256 * 1024 * 1024;

/// Bytes enough to recognise an image.
const SIGNATURE_BYTES: usize = 12;

/// File to attach, as the interface hands it over.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Attachable {
    /// File of the disk: system picker, drop, copied file (F235).
    Path(PathBuf),
    /// Image pasted from the clipboard (F235).
    Pasted {
        /// Name the interface gives it, e.g. `image.png`.
        name: String,
        /// Its bytes.
        bytes: Vec<u8>,
    },
}

impl fmt::Debug for Attachable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(path) => f.debug_tuple("Path").field(path).finish(),
            Self::Pasted { name, bytes } => f
                .debug_struct("Pasted")
                .field("name", name)
                .field("bytes", &bytes.len())
                .finish(),
        }
    }
}

impl Attachable {
    /// Image pasted from the clipboard, named `image.<extension>` after
    /// its MIME type (`image/png` → `image.png`); `image` for another
    /// type, which its preparation will judge.
    pub fn pasted_image(mime_type: &str, bytes: Vec<u8>) -> Self {
        let extension = match mime_type {
            "image/png" => ".png",
            "image/jpeg" | "image/jpg" => ".jpg",
            "image/webp" => ".webp",
            "image/gif" => ".gif",
            _ => "",
        };
        Self::Pasted {
            name: format!("image{extension}"),
            bytes,
        }
    }

    /// Name to send it under; `None` for a path without a file name.
    pub(crate) fn name(&self) -> Option<FileName> {
        match self {
            Self::Path(path) => upload_name(&path.file_name()?.to_string_lossy()),
            Self::Pasted { name, .. } => upload_name(name),
        }
    }

    /// What tells it apart before it is read: its path.
    pub(crate) fn key(&self) -> Option<SourceKey> {
        match self {
            Self::Path(path) => Some(SourceKey::Path(path.clone())),
            Self::Pasted { .. } => None,
        }
    }
}

#[cfg(test)]
#[test]
fn a_pasted_image_is_named_after_its_type() {
    let named = |mime| match Attachable::pasted_image(mime, vec![1]) {
        Attachable::Pasted { name, .. } => name,
        Attachable::Path(_) => String::new(),
    };
    assert_eq!(named("image/png"), "image.png");
    assert_eq!(named("image/jpeg"), "image.jpg");
    assert_eq!(named("image/tiff"), "image");
}

/// What makes two attached files the same: the same path on the disk, or
/// the same pasted bytes (their SHA-256).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum SourceKey {
    Path(PathBuf),
    Pasted([u8; 32]),
}

/// Bytes held in memory, never empty, their size known by construction.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Payload {
    bytes: Arc<[u8]>,
    size: FileSize,
}

impl Payload {
    pub(crate) fn new(bytes: Vec<u8>) -> Result<Self, LoadError> {
        let size = file_size(bytes.len() as u64)?;
        Ok(Self {
            bytes: bytes.into(),
            size,
        })
    }

    /// The bytes.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Where the bytes to send are.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Body {
    /// The file itself, sent as it is.
    Disk { path: PathBuf, size: FileSize },
    /// Bytes held in memory: a rewritten image or a pasted file.
    Memory(Payload),
}

impl Body {
    /// Size of what is sent.
    pub(crate) fn size(&self) -> FileSize {
        match self {
            Self::Disk { size, .. } => *size,
            Self::Memory(payload) => payload.size,
        }
    }

    /// What the upload sends: read from the disk, or the bytes in memory.
    pub(crate) fn content(&self) -> Content {
        match self {
            Self::Disk { path, size } => Content::Disk {
                path: path.clone(),
                size: size.get(),
            },
            Self::Memory(payload) => Content::Memory(Arc::clone(&payload.bytes)),
        }
    }
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disk { path, size } => f
                .debug_struct("Disk")
                .field("path", path)
                .field("size", &size.get())
                .finish(),
            Self::Memory(payload) => write!(f, "Memory({} bytes)", payload.size.get()),
        }
    }
}

/// Attached file once loaded and prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Loaded {
    pub(crate) body: Body,
    /// Image: what is announced and its thumbnail.
    pub(crate) preview: Option<Preview>,
    pub(crate) key: SourceKey,
    /// Rewritten in JPEG: its name takes the `.jpg` extension.
    pub(crate) conversion: Conversion,
}

/// Why a file is not loaded.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    /// The system could not read it.
    #[error("file unreadable: {0}")]
    Io(#[from] std::io::Error),
    /// Empty file (F234).
    #[error("empty file")]
    Empty,
    /// Above what the protocol describes (1 GiB).
    #[error("file above 1 GiB")]
    Oversized,
    /// Readable image that cannot be prepared.
    #[error(transparent)]
    Image(#[from] ImageRefusal),
}

fn file_size(size: u64) -> Result<FileSize, LoadError> {
    match size {
        0 => Err(LoadError::Empty),
        size => FileSize::new(size).map_err(|_| LoadError::Oversized),
    }
}

/// Loads and prepares a file (blocking call); `max` is the server's
/// limit, in bytes. Only the encoded bytes of a rewritten image stay in
/// memory: the file's bytes and the decoded image are dropped before
/// returning.
pub(crate) fn load(source: Attachable, max: u64) -> Result<Loaded, LoadError> {
    match source {
        Attachable::Path(path) => load_path(path, max),
        Attachable::Pasted { bytes, .. } => load_pasted(bytes, max),
    }
}

fn load_path(path: PathBuf, max: u64) -> Result<Loaded, LoadError> {
    let size = file_size(std::fs::metadata(&path)?.len())?;
    let key = SourceKey::Path(path.clone());
    if sniff(&read_head(&path)?).is_none() {
        return finish(Prepared::Plain, || Ok(Body::Disk { path, size }), key);
    }
    if size.get() > MAX_IMAGE_READ_BYTES {
        return Err(ImageRefusal::TooHeavyToRead.into());
    }
    let bytes = std::fs::read(&path)?;
    let prepared = prepare(&bytes, max)?;
    drop(bytes);
    finish(prepared, || Ok(Body::Disk { path, size }), key)
}

/// Name of a GIF imported from `file`: its name without the last
/// extension, cut to the length of a name (as the server names a GIF that
/// enters by itself); "GIF" if nothing usable is left.
#[cfg_attr(not(feature = "share"), allow(dead_code, reason = "imported by `app`"))]
pub(crate) fn import_name(file: &str) -> Option<GifName> {
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.trim().is_empty() => stem,
        Some(_) | None => file,
    };
    let cut: String = stem.trim().chars().take(MAX_NAME_CHARS).collect();
    GifName::new(cut.trim())
        .or_else(|_| GifName::new("GIF"))
        .ok()
}

fn load_pasted(bytes: Vec<u8>, max: u64) -> Result<Loaded, LoadError> {
    let key = SourceKey::Pasted(Sha256::digest(&bytes).into());
    let prepared = prepare(&bytes, max)?;
    // A GIF or a plain file is sent as it is, byte for byte.
    finish(prepared, || Ok(Body::Memory(Payload::new(bytes)?)), key)
}

/// What is sent: the rewritten bytes, or else the `original`.
fn finish(
    prepared: Prepared,
    original: impl FnOnce() -> Result<Body, LoadError>,
    key: SourceKey,
) -> Result<Loaded, LoadError> {
    let (body, preview, conversion) = match prepared {
        Prepared::Plain => (original()?, None, Conversion::Kept),
        Prepared::Gif(preview) => (original()?, Some(preview), Conversion::Kept),
        Prepared::Rewritten {
            bytes,
            preview,
            conversion,
        } => (
            Body::Memory(Payload::new(bytes)?),
            Some(preview),
            conversion,
        ),
    };
    Ok(Loaded {
        body,
        preview,
        key,
        conversion,
    })
}

fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(SIGNATURE_BYTES);
    File::open(path)?
        .take(SIGNATURE_BYTES as u64)
        .read_to_end(&mut head)?;
    Ok(head)
}

#[cfg(test)]
#[path = "attach_tests.rs"]
mod tests;
