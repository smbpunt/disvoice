//! A preview as the storage keeps it (migration 0021): its texts, already
//! cleaned and bounded (F416), and its pictures with their contents in the
//! blobs. No address read in a page is part of it (F417): the link and the
//! normalized address come from the message only.

use disvoice_protocol::{
    LinkPreview, PreviewAddress, PreviewContent, PreviewDescription, PreviewHost, PreviewLabel,
    PreviewPicture, PreviewPictureId, PreviewPixels, PreviewTitle, PreviewUrl, Timestamp,
};

use super::reading::Card;
use crate::files::BlobHash;
use crate::random::{self, RandomError};

/// State of the preview of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewState {
    /// Sent with the message.
    Shown,
    /// Removed by its author or an admin (T148): only the link stays, and
    /// it never comes back.
    Removed,
}

/// A re-encoded picture of a preview, stored in the blobs (F388).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredPicture {
    /// Public identifier, drawn at random for this preview.
    pub(crate) id: PreviewPictureId,
    /// Its content.
    pub(crate) hash: BlobHash,
    /// Bytes of the content.
    pub(crate) size: u64,
    /// Width, in pixels.
    pub(crate) width: PreviewPixels,
    /// Height, in pixels.
    pub(crate) height: PreviewPixels,
}

impl StoredPicture {
    fn public(&self) -> PreviewPicture {
        PreviewPicture {
            id: self.id.clone(),
            width: self.width,
            height: self.height,
        }
    }

    /// The same content under a new identifier (a reused preview, F392).
    fn renamed(self) -> Result<Self, RandomError> {
        Ok(Self {
            id: random::preview_picture_id()?,
            ..self
        })
    }
}

/// What a stored preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StoredContent {
    /// A web page (F384).
    Page {
        site_name: Option<PreviewLabel>,
        title: PreviewTitle,
        description: Option<PreviewDescription>,
        thumbnail: Option<StoredPicture>,
    },
    /// A YouTube video (F385).
    Video {
        title: PreviewTitle,
        author: Option<PreviewLabel>,
        thumbnail: Option<StoredPicture>,
    },
    /// A direct link to an image (F386).
    Image {
        thumbnail: StoredPicture,
        picture: StoredPicture,
    },
}

impl StoredContent {
    /// The content of a card, with its thumbnail if one was obtained.
    pub(crate) fn card(card: Card, thumbnail: Option<StoredPicture>) -> Self {
        match card {
            Card::Page {
                site_name,
                title,
                description,
            } => Self::Page {
                site_name,
                title,
                description,
                thumbnail,
            },
            Card::Video { title, author } => Self::Video {
                title,
                author,
                thumbnail,
            },
        }
    }

    /// Its pictures.
    pub(crate) fn pictures(&self) -> Vec<&StoredPicture> {
        match self {
            Self::Page { thumbnail, .. } | Self::Video { thumbnail, .. } => {
                thumbnail.iter().collect()
            }
            Self::Image { thumbnail, picture } => vec![thumbnail, picture],
        }
    }

    /// The same content without any picture (total quota reached, F389): a
    /// card without its thumbnail; nothing for a direct link to an image.
    pub(crate) fn without_pictures(self) -> Option<Self> {
        match self {
            Self::Page {
                site_name,
                title,
                description,
                ..
            } => Some(Self::Page {
                site_name,
                title,
                description,
                thumbnail: None,
            }),
            Self::Video { title, author, .. } => Some(Self::Video {
                title,
                author,
                thumbnail: None,
            }),
            Self::Image { .. } => None,
        }
    }

    fn public(&self) -> PreviewContent {
        match self {
            Self::Page {
                site_name,
                title,
                description,
                thumbnail,
            } => PreviewContent::Page {
                site_name: site_name.clone(),
                title: title.clone(),
                description: description.clone(),
                thumbnail: thumbnail.as_ref().map(StoredPicture::public),
            },
            Self::Video {
                title,
                author,
                thumbnail,
            } => PreviewContent::Video {
                title: title.clone(),
                author: author.clone(),
                thumbnail: thumbnail.as_ref().map(StoredPicture::public),
            },
            Self::Image { thumbnail, picture } => PreviewContent::Image {
                thumbnail: thumbnail.public(),
                picture: picture.public(),
            },
        }
    }

    fn renamed(self) -> Result<Self, RandomError> {
        let rename = |picture: Option<StoredPicture>| picture.map(StoredPicture::renamed);
        Ok(match self {
            Self::Page {
                site_name,
                title,
                description,
                thumbnail,
            } => Self::Page {
                site_name,
                title,
                description,
                thumbnail: rename(thumbnail).transpose()?,
            },
            Self::Video {
                title,
                author,
                thumbnail,
            } => Self::Video {
                title,
                author,
                thumbnail: rename(thumbnail).transpose()?,
            },
            Self::Image { thumbnail, picture } => Self::Image {
                thumbnail: thumbnail.renamed()?,
                picture: picture.renamed()?,
            },
        })
    }
}

/// A preview as stored, without the link of its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredPreview {
    /// Normalized address of the link (F417).
    pub(crate) address: PreviewAddress,
    /// Real host of the link (F418).
    pub(crate) host: PreviewHost,
    /// When the load it comes from ended; a reused preview keeps it (F392).
    pub(crate) loaded_at: Timestamp,
    /// What it shows.
    pub(crate) content: StoredContent,
}

impl StoredPreview {
    /// The preview of a message whose link is `url`, as the protocol carries
    /// it; `None` if the protocol types refuse it.
    pub(crate) fn link_preview(&self, url: &PreviewUrl) -> Option<LinkPreview> {
        let (address, host) = (self.address.clone(), self.host.clone());
        LinkPreview::new(url.clone(), address, host, self.content.public()).ok()
    }

    /// The same preview for another message: same contents, new picture
    /// identifiers (F392), so that each message decides who reads them.
    pub(crate) fn renamed(self) -> Result<Self, RandomError> {
        Ok(Self {
            content: self.content.renamed()?,
            ..self
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(id: &str, side: u64) -> StoredPicture {
        StoredPicture {
            id: PreviewPictureId::new(id).unwrap(),
            hash: BlobHash::parse(&"a".repeat(64)).unwrap(),
            size: 10,
            width: PreviewPixels::new(side).unwrap(),
            height: PreviewPixels::new(side).unwrap(),
        }
    }

    fn image() -> StoredPreview {
        StoredPreview {
            address: PreviewAddress::new("https://a.example/x.png").unwrap(),
            host: PreviewHost::new("a.example").unwrap(),
            loaded_at: Timestamp(5),
            content: StoredContent::Image {
                thumbnail: picture("t", 400),
                picture: picture("p", 1600),
            },
        }
    }

    #[test]
    fn a_renamed_preview_keeps_its_contents_under_new_identifiers() {
        let original = image();
        let renamed = original.clone().renamed().unwrap();
        let (before, after) = (original.content.pictures(), renamed.content.pictures());
        for (before, after) in before.iter().zip(&after) {
            assert_eq!(before.hash, after.hash);
            assert_ne!(before.id, after.id);
        }
        assert_eq!(renamed.loaded_at, original.loaded_at);
    }

    #[test]
    fn without_pictures_a_card_stays_and_an_image_goes() {
        assert_eq!(image().content.without_pictures(), None);
        let card = StoredContent::Video {
            title: PreviewTitle::new("T").unwrap(),
            author: None,
            thumbnail: Some(picture("t", 10)),
        };
        let bare = card.without_pictures().unwrap();
        assert!(bare.pictures().is_empty());
    }

    #[test]
    fn the_link_of_the_preview_is_that_of_the_message() {
        let url = PreviewUrl::new("HTTPS://A.example/x.png").unwrap();
        let preview = image().link_preview(&url).unwrap();
        assert_eq!(preview.url(), &url);
        assert_eq!(preview.address().as_str(), "https://a.example/x.png");
    }
}
