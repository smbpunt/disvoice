//! Import of a theme (F500 to F503): the file chosen and the image it names,
//! next to it, read, checked whole and prepared. Nothing is written: a
//! refused import changes nothing. Blocking calls, slow on a large image.

use std::path::Path;
use std::sync::Arc;

use super::file;
use super::library::ImportedId;
use super::picture::{self, Opened};
use super::source::{Links, SourceError, read_bounded};
use crate::app::backdrop::BackdropPicture;
use disvoice_protocol::ThemeValues;
use disvoice_theme::{
    ColorKey, ContrastWarning, ImageName, ImageProblem, MAX_IMAGE_BYTES, MAX_THEME_BYTES, Reading,
    Rejected, Theme, ThemeName,
};

/// Why a theme is not imported: nothing has changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportRefusal {
    /// The chosen file cannot be read; what the system says of it.
    #[error("theme file not read: {0}")]
    Unreadable(String),
    /// What was chosen is a folder, a named pipe or a device.
    #[error("not a regular file")]
    NotAFile,
    /// The file or its image has problems, all listed (F500).
    #[error(transparent)]
    Invalid(Rejected),
    /// 32 themes are already there (F503).
    #[error("no room for another theme")]
    Full,
    /// The preparation failed or was interrupted, through no fault of the
    /// file: the log says why.
    #[error("theme not prepared")]
    NotPrepared,
    /// The theme could not be written; what the system says of it.
    #[error("theme not kept: {0}")]
    NotKept(String),
}

/// A theme checked, ready to be written.
#[derive(Debug, Clone)]
pub(crate) struct PreparedTheme {
    pub(super) theme: Arc<Theme>,
    /// The file as its author wrote it.
    source: Vec<u8>,
    /// Prepared image, if the theme has one.
    pub(crate) picture: Option<BackdropPicture>,
    /// What the client folder keeps, and its digest.
    pub(super) file: Vec<u8>,
    pub(super) digest: [u8; 32],
    /// Texts that are hard to read (F501).
    pub(crate) warnings: Vec<ContrastWarning>,
}

impl PreparedTheme {
    pub(crate) fn id(&self) -> ImportedId {
        ImportedId::of(self.name())
    }

    pub(crate) fn name(&self) -> &ThemeName {
        &self.theme.name
    }

    pub(crate) fn theme(&self) -> &Arc<Theme> {
        &self.theme
    }

    /// The file, as a server takes it (F506). Never `None`: what the protocol
    /// refuses, a theme that imports does not hold.
    pub(crate) fn values(&self) -> Option<ThemeValues> {
        let source = std::str::from_utf8(&self.source).ok()?;
        ThemeValues::new(source).ok()
    }
}

/// Reads and prepares the theme of the chosen file.
pub(crate) fn read_theme(path: &Path) -> Result<PreparedTheme, ImportRefusal> {
    let source =
        read_bounded(path, MAX_THEME_BYTES as u64, Links::Followed).map_err(
            |error| match error {
                SourceError::NotAFile => ImportRefusal::NotAFile,
                SourceError::System(error) => ImportRefusal::Unreadable(error.to_string()),
            },
        )?;
    let mut reading = Reading::new(&source);
    // Checked even if the file has problems: all are listed at once.
    let image = match reading.image().map(|name| image_beside(path, name)) {
        None => None,
        Some(Ok(image)) => Some(image),
        Some(Err(problem)) => {
            reading.refuse_image(problem);
            None
        }
    };
    let theme = reading.finish().map_err(ImportRefusal::Invalid)?;
    prepare(theme, &source, image)
}

fn prepare(
    theme: Theme,
    source: &[u8],
    image: Option<Opened>,
) -> Result<PreparedTheme, ImportRefusal> {
    let background = theme.colors.get(ColorKey::Background).rgb;
    let prepared = image.map(|image| picture::prepare(image, background));
    let (bytes, tones) = prepared
        .transpose()
        .map_err(|error| {
            tracing::warn!("background image not encoded: {error}");
            ImportRefusal::NotPrepared
        })?
        .unzip();
    let (file, digest) = file::encode(&theme.name, source, bytes.as_deref());
    Ok(PreparedTheme {
        warnings: theme.contrast_warnings(tones.flatten()),
        picture: bytes.map(|bytes| BackdropPicture::new(bytes.into())),
        theme: Arc::new(theme),
        source: source.to_vec(),
        file,
        digest,
    })
}

/// The image `name` in the folder of the theme file. The name has no path
/// ([`ImageName`]), and a link is not followed: it stays in this folder.
fn image_beside(theme: &Path, name: &ImageName) -> Result<Opened, ImageProblem> {
    let path = theme.with_file_name(name.as_str());
    // One byte more than the bound is refused by its weight.
    let bytes = read_bounded(&path, MAX_IMAGE_BYTES, Links::Refused).map_err(|error| {
        tracing::info!("background image not read: {error}");
        ImageProblem::Missing
    })?;
    picture::open(&bytes)
}
