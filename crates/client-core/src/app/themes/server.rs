//! The themes of the servers (F509), one copy at most for each address, as
//! pure values: what the server gave, checked again by the client, that a
//! copy read from the disk goes through too. Two servers never share a copy,
//! even under the same identifier. What to ask and when is said by
//! [`session`], the files are those of [`disk`].

pub(crate) mod disk;
mod file;
pub(crate) mod image;
pub(crate) mod session;

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ServerTheme, ThemeBackground, ThemeId, ThemeValues};
use disvoice_theme::{Rejected, Theme};
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;

/// Why the theme of a server is ignored: that of the member stays.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub(crate) enum Invalid {
    /// The values are not a theme.
    #[error("{0}")]
    Values(#[from] Rejected),
    /// The values name an image and none comes with them, or the reverse.
    #[error("the values and the background image do not go together")]
    Background,
}

/// The background image of a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CopyImage {
    /// The theme has none.
    None,
    /// Announced so, and not at hand yet: the theme applies without it.
    Missing(ThemeBackground),
    /// What the server gave is not the image it announced: not asked again.
    Refused,
    /// In the file of the copy.
    Kept(ThemeBackground),
}

/// The theme of a server, checked. Only [`Self::checked`] builds one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ServerCopy {
    id: ThemeId,
    values: ThemeValues,
    theme: Arc<Theme>,
    pub(crate) image: CopyImage,
}

impl ServerCopy {
    /// Never believes the server (F507): its values go through the same code
    /// as any theme file, and name an image if and only if one is announced.
    pub(crate) fn checked(given: ServerTheme) -> Result<Self, Invalid> {
        let ServerTheme {
            id,
            values,
            background,
        } = given;
        let image = background.map_or(CopyImage::None, CopyImage::Missing);
        Self::with_image(id, values, image)
    }

    fn with_image(id: ThemeId, values: ThemeValues, image: CopyImage) -> Result<Self, Invalid> {
        let theme = Theme::parse(values.as_str().as_bytes())?;
        if theme.backdrop.image.is_some() == matches!(image, CopyImage::None) {
            return Err(Invalid::Background);
        }
        Ok(Self {
            id,
            values,
            theme: Arc::new(theme),
            image,
        })
    }

    pub(crate) fn id(&self) -> ThemeId {
        self.id
    }

    pub(super) fn theme(&self) -> &Arc<Theme> {
        &self.theme
    }

    /// Is its image in its file?
    pub(super) fn keeps_image(&self) -> bool {
        matches!(self.image, CopyImage::Kept(_))
    }
}

/// An image in memory, with whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    address: ServerAddress,
    theme: ThemeId,
    picture: BackdropPicture,
}

/// The copies, by address.
#[derive(Debug, Clone, Default)]
pub(crate) struct ServerCopies {
    copies: HashMap<ServerAddress, ServerCopy>,
    /// Image of the theme that applies, the only one in memory (X16).
    held: Option<Held>,
}

impl ServerCopies {
    /// The copies read from the disk at launch.
    pub(crate) fn loaded(copies: HashMap<ServerAddress, ServerCopy>) -> Self {
        Self { copies, held: None }
    }

    /// The copy of the server at `address`.
    pub(crate) fn get(&self, address: &ServerAddress) -> Option<&ServerCopy> {
        self.copies.get(address)
    }

    /// `copy` takes the place of the one of this server.
    pub(crate) fn put(&mut self, address: ServerAddress, copy: ServerCopy) {
        self.copies.insert(address, copy);
    }

    /// Was there a copy to remove?
    pub(crate) fn remove(&mut self, address: &ServerAddress) -> bool {
        self.copies.remove(address).is_some()
    }

    /// The copy of `address`, if it is that of the theme `id`.
    fn copy_mut(&mut self, address: &ServerAddress, id: ThemeId) -> Option<&mut ServerCopy> {
        self.copies.get_mut(address).filter(|copy| copy.id == id)
    }

    /// Image of the theme of `address`, if it is in memory.
    pub(super) fn picture(&self, address: &ServerAddress) -> Option<&BackdropPicture> {
        let id = self.get(address)?.id;
        let held = self.held.as_ref()?;
        (held.address == *address && held.theme == id).then_some(&held.picture)
    }

    /// The image of this theme is in memory, received or read again.
    pub(crate) fn hold(
        &mut self,
        address: ServerAddress,
        theme: ThemeId,
        picture: BackdropPicture,
    ) {
        self.held = Some(Held {
            address,
            theme,
            picture,
        });
    }

    /// The theme whose image is in memory.
    #[cfg(test)]
    pub(super) fn held(&self) -> Option<(ServerAddress, ThemeId)> {
        let held = self.held.as_ref()?;
        Some((held.address.clone(), held.theme))
    }

    /// The image leaves the memory, unless it is that of `kept`.
    pub(super) fn release_all_but(&mut self, kept: Option<(&ServerAddress, ThemeId)>) {
        self.held
            .take_if(|held| kept != Some((&held.address, held.theme)));
    }

    /// The file of the copy no longer holds its image: to be asked again.
    pub(crate) fn image_lost(&mut self, address: &ServerAddress, theme: ThemeId) {
        if let Some(copy) = self.copy_mut(address, theme)
            && let CopyImage::Kept(background) = copy.image
        {
            copy.image = CopyImage::Missing(background);
        }
    }
}
