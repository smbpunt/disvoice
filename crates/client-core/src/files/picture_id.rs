//! What a picture of the displayed thread is (F240, F386): an image
//! attached to a message, or a picture of a link preview, known by its
//! opaque identifier only (F427). The thumbnails, their fetches, the
//! viewer and the picture cache of the interface are keyed by it.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use disvoice_protocol::{FileId, PreviewPictureId};

use super::transfer::Remote;

/// A picture of the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureId {
    /// An image attached to a message.
    File(FileId),
    /// A picture of a link preview, served by `GET /previews/<id>`: the
    /// thumbnail of a card, or the thumbnail or display version of a
    /// direct image link.
    Preview(PreviewPictureId),
}

impl PictureId {
    /// The attached file, if it is one.
    pub fn file(&self) -> Option<FileId> {
        match self {
            Self::File(file) => Some(*file),
            Self::Preview(_) => None,
        }
    }

    /// Where its bytes are asked for.
    pub(crate) fn remote(&self) -> Remote {
        match self {
            Self::File(file) => Remote::File(*file),
            Self::Preview(picture) => Remote::Preview(picture.clone()),
        }
    }

    /// Kind then identifier: the order of a sorted list.
    fn rank(&self) -> (u8, u64, &str) {
        match self {
            Self::File(file) => (0, file.get(), ""),
            Self::Preview(picture) => (1, 0, picture.as_str()),
        }
    }
}

impl Hash for PictureId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.rank().hash(state);
    }
}

impl PartialOrd for PictureId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PictureId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl From<FileId> for PictureId {
    fn from(file: FileId) -> Self {
        Self::File(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(id: &str) -> PictureId {
        PictureId::Preview(PreviewPictureId::new(id).unwrap_or_else(|error| panic!("{error}")))
    }

    fn file(id: u64) -> PictureId {
        PictureId::File(FileId::new(id).unwrap_or_else(|error| panic!("{error}")))
    }

    /// A file and a picture of a preview are never the same picture; the
    /// order puts the files first.
    #[test]
    fn files_and_preview_pictures_are_told_apart() {
        let mut pictures = vec![preview("b"), file(2), preview("a"), file(1), file(2)];
        pictures.sort_unstable();
        pictures.dedup();
        assert_eq!(pictures, [file(1), file(2), preview("a"), preview("b")]);
        assert_eq!(file(1).file().map(FileId::get), Some(1));
        assert_eq!(preview("1").file(), None);
        assert_eq!(preview("a1").remote().path(), "/previews/a1");
    }
}
