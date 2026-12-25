//! The imported themes (F503, F504), as pure values: what is kept of each,
//! those that cannot be read any more, and what an import changes.

use std::sync::Arc;

use disvoice_theme::{Theme, ThemeName};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::import::PreparedTheme;
use crate::app::backdrop::BackdropPicture;
use crate::app::interface_prefs::ThemeChoice;

/// Most imported themes (F503), those that cannot be read included.
pub(crate) const MAX_IMPORTED: usize = 32;

/// Bytes of an [`ImportedId`].
const ID_BYTES: usize = 16;

/// An imported theme, named after its folded name
/// ([`ThemeName::folded`]): two themes of the same name are the same one, and
/// a theme replaced stays the chosen one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ImportedId([u8; ID_BYTES]);

impl ImportedId {
    /// Identifier of the theme of this name.
    pub(crate) fn of(name: &ThemeName) -> Self {
        let digest: [u8; 32] = Sha256::digest(name.folded()).into();
        let (id, _) = digest.split_first_chunk().unwrap_or((&[0; ID_BYTES], &[]));
        Self(*id)
    }

    /// Reads [`Self::to_hex`] back, and nothing else.
    pub(crate) fn from_hex(text: &str) -> Option<Self> {
        let mut id = [0; ID_BYTES];
        hex::decode_to_slice(text, &mut id).ok()?;
        let id = Self(id);
        (id.to_hex() == text).then_some(id)
    }

    /// 32 lower case hexadecimal digits.
    pub(crate) fn to_hex(self) -> String {
        hex::encode(self.0)
    }
}

impl From<ImportedId> for String {
    fn from(id: ImportedId) -> Self {
        id.to_hex()
    }
}

/// Text that is not an [`ImportedId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not the identifier of an imported theme")]
pub struct NotAnId;

impl TryFrom<String> for ImportedId {
    type Error = NotAnId;

    fn try_from(text: String) -> Result<Self, NotAnId> {
        Self::from_hex(&text).ok_or(NotAnId)
    }
}

/// Why an imported theme cannot be applied any more (F504).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeFault {
    /// Its file is damaged, incomplete or cannot be opened, or it breaks a
    /// rule added since.
    Damaged,
    /// Its file is heavier than any the client writes.
    TooHeavy,
    /// Made for a later version of Disvoice.
    NewerFormat,
    /// One too many: 32 others were read before it.
    TooMany,
}

/// An imported theme at hand.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) id: ImportedId,
    /// `None` if the file is too damaged to tell.
    pub(crate) name: Option<ThemeName>,
    pub(crate) content: Result<Content, ThemeFault>,
}

/// A theme that can be applied.
#[derive(Debug, Clone)]
pub(crate) struct Content {
    pub(crate) theme: Arc<Theme>,
    /// Digest of its file, that tells whether another import differs.
    pub(crate) digest: [u8; 32],
}

/// What importing a theme does to the others (F503).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrival {
    /// None has its name, or it is the same: nothing to ask.
    Welcome,
    /// One of the same name, but not the same, to be replaced.
    Replaces,
    /// No room for it.
    Full,
}

/// The imported themes, in the order of the menu: by name, those without one
/// last.
#[derive(Debug, Clone, Default)]
pub(crate) struct Library {
    entries: Vec<Entry>,
    /// Image of the chosen theme, the only one in memory (X16).
    picture: Option<(ImportedId, BackdropPicture)>,
}

impl Library {
    pub(crate) fn new(entries: Vec<Entry>) -> Self {
        let mut library = Self {
            entries,
            picture: None,
        };
        library.sort();
        library
    }

    fn sort(&mut self) {
        self.entries.sort_by_cached_key(|entry| {
            let name = entry.name.as_ref().map(ThemeName::folded);
            (name.is_none(), name, entry.id)
        });
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn entry(&self, id: ImportedId) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The theme `id`, if it can be applied.
    pub(super) fn theme(&self, id: ImportedId) -> Option<&Arc<Theme>> {
        let content = self.entry(id)?.content.as_ref().ok()?;
        Some(&content.theme)
    }

    /// Image of the theme `id`, if it is in memory.
    pub(super) fn picture(&self, id: ImportedId) -> Option<&BackdropPicture> {
        let (held, picture) = self.picture.as_ref()?;
        (*held == id).then_some(picture)
    }

    /// What importing `theme` would do.
    pub(crate) fn arrival(&self, theme: &PreparedTheme) -> Arrival {
        match self.entry(theme.id()).map(|entry| &entry.content) {
            Some(Ok(content)) if content.digest == theme.digest => Arrival::Welcome,
            // Replaced, it would still be one too many at the next launch,
            // unless another has been removed since.
            Some(Err(ThemeFault::TooMany)) if self.entries.len() > MAX_IMPORTED => Arrival::Full,
            Some(_) => Arrival::Replaces,
            None if self.entries.len() >= MAX_IMPORTED => Arrival::Full,
            None => Arrival::Welcome,
        }
    }

    /// `theme`, now on the disk, takes its place, its image in memory: the
    /// former one if it is the same, so that it is not decoded again.
    pub(crate) fn put(&mut self, theme: &PreparedTheme) {
        let id = theme.id();
        let held = self.picture(id).cloned();
        self.picture = theme.picture.clone().map(|new| {
            let same = held.filter(|held| held.same_file(&new));
            (id, same.unwrap_or(new))
        });
        self.remove(id);
        self.entries.push(Entry {
            id,
            name: Some(theme.name().clone()),
            content: Ok(Content {
                theme: Arc::clone(&theme.theme),
                digest: theme.digest,
            }),
        });
        self.sort();
    }

    pub(crate) fn remove(&mut self, id: ImportedId) {
        self.entries.retain(|entry| entry.id != id);
    }

    /// The file of `id` cannot be read any more.
    pub(crate) fn spoil(&mut self, id: ImportedId, fault: ThemeFault) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.content = Err(fault);
        }
    }

    /// `choice` is the chosen theme: the image of any other leaves the
    /// memory. Returns the theme whose image is to be read, if any.
    pub(crate) fn follow(&mut self, choice: ThemeChoice) -> Option<ImportedId> {
        self.picture
            .take_if(|(held, _)| choice != ThemeChoice::Imported(*held));
        let ThemeChoice::Imported(id) = choice else {
            return None;
        };
        let wanted = self.theme(id)?.backdrop.image.is_some();
        (wanted && self.picture.is_none()).then_some(id)
    }

    /// The image of `id` has been read.
    pub(crate) fn hold(&mut self, id: ImportedId, picture: BackdropPicture) {
        self.picture = Some((id, picture));
    }
}
