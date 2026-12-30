//! Files of the messages in the model (F236 to F238, F243): sends with
//! their outbox, the files of the message being edited, downloads, the
//! "Files" setting of a channel; and here, what the engine's transfers
//! tell the model: an upload granted, sent or failed, a download finished
//! or failed, and the bytes moved so far.

use std::sync::Arc;

use disvoice_protocol::{AvatarId, FileId, GifId, ThemeId, UploadId};

pub(crate) mod channel_files;
pub(crate) mod downloads;
pub(crate) mod edit_files;
pub(crate) mod outbox;
pub(crate) mod pictures;
mod preview_pictures;
pub(crate) mod sending;
mod thread_gifs;
pub(crate) mod viewer;
mod viewing;

use super::AppModel;
use crate::app::command::{Command, Purpose};
use crate::app::states::ServerStates;
use crate::app::themes::server::session::Fetched;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Place;
use crate::files::transfer::Saved;
use crate::i18n::TransferWhy;
use crate::servers::{RequestError, ServerId};
use outbox::SendId;
use pictures::FetchPart;

/// Outcome of a step of a transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TransferEvent {
    /// The server granted an upload to file `index` of a send.
    Begun {
        server: ServerId,
        send: SendId,
        index: usize,
        upload: UploadId,
    },
    /// File `index` of a send (and its thumbnail) received whole.
    Sent { send: SendId, index: usize },
    /// File `index` of a send not sent.
    UploadFailed {
        send: SendId,
        index: usize,
        why: TransferWhy,
    },
    /// A download is written.
    Downloaded {
        server: ServerId,
        file: FileId,
        saved: Saved,
    },
    /// A download failed; nothing is left of it.
    DownloadFailed {
        server: ServerId,
        file: FileId,
        why: TransferWhy,
    },
    /// A picture of the thread `place` is in memory.
    Fetched {
        place: Place,
        picture: PictureId,
        part: FetchPart,
        bytes: Arc<[u8]>,
    },
    /// A picture could not be fetched.
    FetchFailed {
        place: Place,
        picture: PictureId,
        part: FetchPart,
        why: TransferWhy,
    },
    /// A picture of a GIF of the library is in memory (F250).
    GifFetched {
        server: ServerId,
        gif: GifId,
        part: FetchPart,
        bytes: Arc<[u8]>,
    },
    /// A picture of a GIF could not be fetched.
    GifFetchFailed {
        server: ServerId,
        gif: GifId,
        part: FetchPart,
    },
    /// A profile picture is in memory (F300).
    PhotoFetched {
        server: ServerId,
        avatar: AvatarId,
        bytes: Arc<[u8]>,
    },
    /// A profile picture could not be fetched.
    PhotoFetchFailed {
        server: ServerId,
        avatar: AvatarId,
        why: TransferWhy,
    },
    /// The fetch of the background image of a server's theme is over (F509).
    ThemeImage {
        server: ServerId,
        theme: ThemeId,
        outcome: Fetched,
    },
}

/// A transfer whose bytes are counted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TransferKey {
    /// File `index` of a send.
    Upload(SendId, usize),
    /// Download of a file of a server.
    Download(ServerId, FileId),
    /// A picture of the thread fetched into memory.
    Fetch(ServerId, PictureId, FetchPart),
    /// A picture of a GIF of the library fetched into memory, by the text
    /// of its opaque identifier.
    Gif(ServerId, String, FetchPart),
    /// A profile picture fetched into memory, by the text of its
    /// identifier (F300).
    Photo(ServerId, String),
    /// The background image of a server's theme (F509).
    Theme(ServerId, ThemeId),
}

/// State of the files of the messages.
#[derive(Debug, Clone, Default)]
pub(crate) struct FilesState {
    /// Messages with files being sent (F237).
    pub(crate) outbox: outbox::Outbox,
    /// Files of the message being edited (F238).
    pub(crate) edit: edit_files::EditFiles,
    /// Downloads of this launch (F243).
    pub(crate) downloads: downloads::Downloads,
    /// The system's Downloads folder, if found (F243).
    pub(crate) system_downloads: Option<std::path::PathBuf>,
    /// Pictures of the displayed thread (F240 to F242).
    pub(crate) pictures: pictures::Pictures,
    /// GIF library: shown list, its pictures, imports (F250, F251).
    pub(crate) gifs: crate::app::model::gifs::GifsState,
    /// Profile pictures of the members (F300).
    pub(crate) photos: crate::files::photos::Photos,
    /// Rows of the thread drawn last, for the pictures of their authors.
    pub(crate) rows: crate::app::model::photo_wants::DrawnRows,
    /// What the members wanted were last read from (F300).
    pub(crate) photo_inputs: Option<crate::app::model::photo_wants::PhotoInputs>,
}

impl TransferEvent {
    /// The transfer this event ends, if it ends one.
    pub(crate) fn key(&self) -> Option<TransferKey> {
        match self {
            Self::Begun { .. } => None,
            Self::Sent { send, index } | Self::UploadFailed { send, index, .. } => {
                Some(TransferKey::Upload(*send, *index))
            }
            Self::Downloaded { server, file, .. } | Self::DownloadFailed { server, file, .. } => {
                Some(TransferKey::Download(*server, *file))
            }
            Self::Fetched {
                place,
                picture,
                part,
                ..
            }
            | Self::FetchFailed {
                place,
                picture,
                part,
                ..
            } => Some(TransferKey::Fetch(place.0, picture.clone(), *part)),
            Self::GifFetched {
                server, gif, part, ..
            }
            | Self::GifFetchFailed { server, gif, part } => {
                Some(TransferKey::Gif(*server, gif.as_str().to_owned(), *part))
            }
            Self::PhotoFetched { server, avatar, .. }
            | Self::PhotoFetchFailed { server, avatar, .. } => {
                Some(TransferKey::Photo(*server, avatar.as_str().to_owned()))
            }
            Self::ThemeImage { server, theme, .. } => Some(TransferKey::Theme(*server, *theme)),
        }
    }
}

impl AppModel {
    /// A step of a transfer.
    pub(crate) fn transfer_event(
        &mut self,
        event: TransferEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        // A picture ended frees a place for the next one (F300).
        let arrived = matches!(
            event,
            TransferEvent::PhotoFetched { .. } | TransferEvent::PhotoFetchFailed { .. }
        );
        let mut commands = self
            .owned_transfer(event, states)
            .unwrap_or_else(|event| self.file_transfer(event, states));
        if arrived {
            commands.extend(self.settle_photos(states));
        }
        commands
    }

    /// A step of a transfer of the files of messages.
    fn file_transfer(&mut self, event: TransferEvent, states: &dyn ServerStates) -> Vec<Command> {
        match event {
            TransferEvent::Begun {
                server,
                send,
                index,
                upload,
            } => self.upload_begun(server, send, index, upload),
            TransferEvent::Sent { send, index } => self.upload_sent(send, index, states),
            TransferEvent::UploadFailed { send, index, why } => {
                self.upload_failed(send, index, why)
            }
            TransferEvent::Downloaded {
                server,
                file,
                saved,
            } => {
                self.files.downloads.done(server, file, saved);
                Vec::new()
            }
            TransferEvent::DownloadFailed { server, file, why } => {
                self.download_failed(server, file, why);
                Vec::new()
            }
            TransferEvent::Fetched {
                place,
                picture,
                part,
                bytes,
            } => {
                self.picture_fetched(place, picture, part, bytes);
                Vec::new()
            }
            TransferEvent::FetchFailed {
                place,
                picture,
                part,
                ..
            } => {
                self.picture_failed(place, picture, part);
                Vec::new()
            }
            // Passed through `owned_transfer`.
            TransferEvent::GifFetched { .. }
            | TransferEvent::GifFetchFailed { .. }
            | TransferEvent::PhotoFetched { .. }
            | TransferEvent::PhotoFetchFailed { .. }
            | TransferEvent::ThemeImage { .. } => Vec::new(),
        }
    }

    /// A request about files failed: said where it belongs.
    pub(crate) fn files_request_failed(&mut self, purpose: &Purpose, error: &RequestError) {
        match purpose {
            Purpose::RemoveFiles { last } => self.removal_failed(*last, error),
            Purpose::ChannelFiles => self.channel_files_failed(error),
            Purpose::CancelUpload => tracing::debug!("upload not cancelled: {error}"),
            // Passed through `gif_answered`.
            Purpose::Gif(_) => {}
            // Passed through `files_posted`; no other purpose comes here.
            Purpose::SendFiles(_)
            | Purpose::Share(_)
            | Purpose::Speaking
            | Purpose::PrioritySpeaker
            | Purpose::Playback
            | Purpose::Jump(..)
            | Purpose::Pin(_)
            | Purpose::Pins(..)
            | Purpose::Search(_)
            | Purpose::Admin(_)
            | Purpose::Storage(_)
            | Purpose::Retention(_)
            | Purpose::Token
            | Purpose::Nickname
            | Purpose::Card(_)
            | Purpose::Profile(_)
            | Purpose::HideConversation
            | Purpose::Typing
            | Purpose::Group
            | Purpose::Rename(..)
            | Purpose::Choice(_)
            | Purpose::ServerPhoto(_)
            | Purpose::PreviewSettings(_)
            | Purpose::VideoLimits
            | Purpose::ServerTheme(_)
            | Purpose::PlaybackOrder(_)
            | Purpose::React
            | Purpose::Reactors(..)
            | Purpose::Reply(_)
            | Purpose::Send(..)
            | Purpose::Edit
            | Purpose::Delete
            | Purpose::RemovePreview
            | Purpose::History(_) => {}
        }
    }

    /// Bytes moved so far by the running transfers.
    pub(crate) fn transfers_progressed(&mut self, moved: &[(TransferKey, u64)]) {
        for (key, bytes) in moved {
            match key.clone() {
                TransferKey::Upload(send, index) => {
                    self.files.outbox.progressed(send, index, *bytes)
                }
                TransferKey::Download(server, file) => {
                    self.files.downloads.progressed(server, file, *bytes);
                }
                // A picture shows no progress.
                TransferKey::Fetch(..)
                | TransferKey::Gif(..)
                | TransferKey::Photo(..)
                | TransferKey::Theme(..) => {}
            }
        }
    }
}
