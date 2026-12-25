//! A transfer waiting for its turn in the line of the engine, and the key
//! of the download or fetch it is.

use disvoice_protocol::{AvatarId, GifId};

use crate::app::model::gifs::pictures::GifFetchOrder;
use crate::app::model::transfers::TransferKey;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::app::model::transfers::outbox::SendId;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::app::model::transfers::sending::UploadOrder;
use crate::app::themes::server::session::ImageOrder;
use crate::servers::ServerId;

/// A transfer waiting for its turn.
#[derive(Debug)]
pub(super) enum Order {
    Upload(UploadOrder),
    Download(DownloadOrder),
    Fetch(FetchOrder),
    Gif(GifFetchOrder),
    /// A profile picture (F300).
    Photo(ServerId, AvatarId),
    /// The background image of a server's theme (F509).
    Theme(ImageOrder),
}

impl Order {
    pub(super) fn server(&self) -> ServerId {
        match self {
            Self::Upload(order) => order.server,
            Self::Download(order) => order.server,
            Self::Fetch(order) => order.place.0,
            Self::Gif(order) => order.server,
            Self::Photo(server, _) => *server,
            Self::Theme(order) => order.server,
        }
    }

    pub(super) fn is_of(&self, send: SendId) -> bool {
        match self {
            Self::Upload(order) => order.send == send,
            Self::Download(_)
            | Self::Fetch(_)
            | Self::Gif(_)
            | Self::Photo(..)
            | Self::Theme(_) => false,
        }
    }

    /// The key of the download or fetch it is, if it is one.
    pub(super) fn key(&self) -> Option<TransferKey> {
        match self {
            Self::Upload(_) => None,
            Self::Download(order) => Some(TransferKey::Download(order.server, order.file)),
            Self::Fetch(order) => Some(TransferKey::Fetch(
                order.place.0,
                order.picture.clone(),
                order.part,
            )),
            Self::Gif(order) => Some(gif_key(order.server, &order.gif, order.part)),
            Self::Photo(server, avatar) => Some(photo_key(*server, avatar)),
            Self::Theme(order) => Some(TransferKey::Theme(order.server, order.theme)),
        }
    }
}

/// Key of the fetch of a profile picture.
pub(super) fn photo_key(server: ServerId, avatar: &AvatarId) -> TransferKey {
    TransferKey::Photo(server, avatar.as_str().to_owned())
}

/// Key of the fetch of a picture of a GIF.
pub(super) fn gif_key(server: ServerId, gif: &GifId, part: FetchPart) -> TransferKey {
    TransferKey::Gif(server, gif.as_str().to_owned(), part)
}

/// Is `key` the fetch of a profile picture of `server`?
pub(super) fn is_photo_of(key: &TransferKey, server: ServerId) -> bool {
    match key {
        TransferKey::Photo(at, _) => *at == server,
        TransferKey::Upload(..)
        | TransferKey::Download(..)
        | TransferKey::Fetch(..)
        | TransferKey::Gif(..)
        | TransferKey::Theme(..) => false,
    }
}
