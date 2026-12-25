//! The transfers that only bring bytes into memory: pictures of the thread
//! (F240 to F242), of the GIF library (F250), of the profiles (F300) and
//! background image of a server's theme (F509).

use std::sync::Arc;

use disvoice_protocol::AvatarId;

use super::super::transfer_orders::{gif_key, photo_key};
use super::super::transfer_tasks::{fetch, fetch_photo, fetch_remote, fetch_theme_image};
use super::{Running, RunningKind, Transfers};
use crate::app::model::gifs::pictures::GifFetchOrder;
use crate::app::model::transfers::pictures::FetchOrder;
use crate::app::model::transfers::{TransferEvent, TransferKey};
use crate::app::themes::server::session::ImageOrder;
use crate::files::transfer::{Progress, Remote};
use crate::servers::{FileAccess, ServerId};

impl Transfers {
    /// Fetches a picture into memory.
    pub(in super::super) fn start_fetch(&mut self, order: FetchOrder, access: Option<FileAccess>) {
        let (place, picture, part) = (order.place, order.picture.clone(), order.part);
        let key = TransferKey::Fetch(place.0, picture.clone(), part);
        let transport = Arc::clone(&self.transport);
        let job = async move {
            match fetch(transport.as_ref(), order, access).await {
                Ok(bytes) => TransferEvent::Fetched {
                    place,
                    picture,
                    part,
                    bytes,
                },
                Err(why) => TransferEvent::FetchFailed {
                    place,
                    picture,
                    part,
                    why,
                },
            }
        };
        self.run_fetch((key, place.0), job);
    }

    /// Fetches a picture of a GIF of the library into memory (F250).
    pub(in super::super) fn start_gif_fetch(
        &mut self,
        order: GifFetchOrder,
        access: Option<FileAccess>,
    ) {
        let (server, gif, part) = (order.server, order.gif.clone(), order.part);
        let key = gif_key(server, &gif, part);
        let transport = Arc::clone(&self.transport);
        let job = async move {
            let wanted = (Remote::Gif(gif.clone()), part, order.size);
            match fetch_remote(transport.as_ref(), wanted, access).await {
                Ok(bytes) => TransferEvent::GifFetched {
                    server,
                    gif,
                    part,
                    bytes,
                },
                Err(_) => TransferEvent::GifFetchFailed { server, gif, part },
            }
        };
        self.run_fetch((key, server), job);
    }

    /// Fetches a profile picture into memory (F300).
    pub(in super::super) fn start_photo_fetch(
        &mut self,
        (server, avatar): (ServerId, AvatarId),
        access: Option<FileAccess>,
    ) {
        let key = photo_key(server, &avatar);
        let transport = Arc::clone(&self.transport);
        let job = async move {
            match fetch_photo(transport.as_ref(), avatar.clone(), access).await {
                Ok(bytes) => TransferEvent::PhotoFetched {
                    server,
                    avatar,
                    bytes,
                },
                Err(why) => TransferEvent::PhotoFetchFailed {
                    server,
                    avatar,
                    why,
                },
            }
        };
        self.run_fetch((key, server), job);
    }

    /// Fetches the background image of a server's theme, checked before the
    /// model has it (F507, F509).
    pub(in super::super) fn start_theme_fetch(
        &mut self,
        order: ImageOrder,
        access: Option<FileAccess>,
    ) {
        let (server, theme) = (order.server, order.theme);
        let transport = Arc::clone(&self.transport);
        let job = async move {
            TransferEvent::ThemeImage {
                server,
                theme,
                outcome: fetch_theme_image(transport.as_ref(), order, access).await,
            }
        };
        self.run_fetch((TransferKey::Theme(server, theme), server), job);
    }

    /// Runs a fetch into memory; its outcome is told to the model.
    fn run_fetch(
        &mut self,
        (key, server): (TransferKey, ServerId),
        job: impl Future<Output = TransferEvent> + Send + 'static,
    ) {
        let done = self.reporter();
        let task = tokio::spawn(async move { done.send(job.await) });
        let running = Running {
            task_number: self.started,
            server,
            task: task.abort_handle(),
            progress: Progress::default(),
            kind: RunningKind::Download,
        };
        self.keep(key, running);
    }
}
