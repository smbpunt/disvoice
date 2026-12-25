//! Atomic writes of local files; with the `files` feature, files
//! attached to messages: loading, image preparation, safe names and
//! transfers with the server (F229, F237, F239, F243).

// Without `share`, nothing reads them yet: the application model does.
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod attach;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod budget;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod decode;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, unused_imports, reason = "shown by `app` (`share`)")
)]
pub(crate) mod display;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod encode;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod name;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "held by `app` (`share`)")
)]
pub(crate) mod photo_failures;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "held by `app` (`share`)")
)]
pub(crate) mod photos;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod picture;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod picture_id;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "run by `app` (`share`)")
)]
pub(crate) mod reveal;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
mod thumbnail;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "held by `app` (`share`)")
)]
pub(crate) mod thumbnails;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, unused_imports, reason = "driven by `app` (`share`)")
)]
pub(crate) mod transfer;

use std::io::Write;
use std::path::Path;

/// Visibility of a written file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Visibility {
    /// Readable by the owner only (secret).
    Private,
    /// Default permissions.
    Default,
}

/// Writes `contents` to a neighbouring temporary file then renames it:
/// the file is never seen half-written.
pub(crate) fn write_atomic(
    path: &Path,
    contents: &[u8],
    visibility: Visibility,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if visibility == Visibility::Private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = visibility;
    let mut file = options.open(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)
}
