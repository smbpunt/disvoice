//! The engine's side of the transfers (F237, F243, F250): orders join the
//! line, the waiting ones start where a server has a free place, and the
//! uploads of a cancelled send are cancelled on the server too.

use disvoice_protocol::{ClientMessage, FileRequest, GifId, ThemeId, UploadId};

use super::transfers::Order;
use crate::app::command::Purpose;
use crate::app::model::gifs::pictures::GifFetchOrder;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::app::model::transfers::outbox::SendId;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::app::model::transfers::sending::UploadOrder;
use crate::app::themes::server::session::ImageOrder;
use crate::files::photos::PhotoChange;
use crate::files::picture_id::PictureId;
use crate::servers::{RequestError, ServerId};

impl super::Engine {
    /// A file of a send joins the line (F237).
    pub(super) fn upload(&mut self, order: UploadOrder) {
        self.transfers.queue(Order::Upload(order));
        self.start_waiting();
    }

    /// A file to download joins the line (F243).
    pub(super) fn download(&mut self, order: DownloadOrder) {
        self.transfers.queue(Order::Download(order));
        self.start_waiting();
    }

    /// A picture to fetch joins the line (F240 to F242).
    pub(super) fn fetch(&mut self, order: FetchOrder) {
        self.transfers.queue(Order::Fetch(order));
        self.start_waiting();
    }

    /// A picture of a GIF of the library joins the line (F250).
    pub(super) fn fetch_gif(&mut self, order: GifFetchOrder) {
        self.transfers.queue(Order::Gif(order));
        self.start_waiting();
    }

    /// A profile picture to fetch joins the line, or one no longer shown
    /// leaves it (F300).
    pub(super) fn photo_order(&mut self, change: PhotoChange) {
        match change {
            PhotoChange::Fetch(server, avatar) => {
                self.transfers.queue(Order::Photo(server, avatar));
            }
            PhotoChange::Cancel(server, avatar) => {
                self.transfers.cancel_photo_fetch(server, &avatar);
            }
        }
        self.start_waiting();
    }

    /// The background image of a server's theme joins the line (F509).
    pub(super) fn fetch_theme_image(&mut self, order: ImageOrder) {
        self.transfers.queue(Order::Theme(order));
        self.start_waiting();
    }

    /// Stops fetching the image of a theme changed since, or whose server is
    /// not on screen any more.
    pub(super) fn cancel_theme_image(&mut self, server: ServerId, theme: ThemeId) {
        self.transfers.cancel_theme_fetch(server, theme);
        self.start_waiting();
    }

    /// Stops fetching a picture of the thread no longer wanted: a cancelled
    /// transfer frees its place, the next one starts.
    pub(super) fn cancel_picture(&mut self, server: ServerId, picture: PictureId, part: FetchPart) {
        self.transfers.cancel_fetch(server, picture, part);
        self.start_waiting();
    }

    /// Stops fetching a picture of a GIF no longer shown (F250).
    pub(super) fn cancel_gif(&mut self, server: ServerId, gif: GifId, part: FetchPart) {
        self.transfers.cancel_gif_fetch(server, gif, part);
        self.start_waiting();
    }

    /// Starts the waiting transfers that have a place: an upload sends
    /// its `begin_upload` only now, and only with a live file session
    /// (otherwise it fails at once, nothing sent).
    pub(super) fn start_waiting(&mut self) {
        while let Some(order) = self.transfers.next_startable() {
            let access = self.manager.file_access(order.server());
            match order {
                Order::Upload(order) => {
                    let (server, target) = (order.server, order.target);
                    let begun = match access {
                        Some(_) => self
                            .manager
                            .begin_upload(server, target, order.spec.clone()),
                        None => Err(RequestError::NotConnected),
                    };
                    self.transfers.start_upload(order, begun, access);
                }
                Order::Download(order) => self.transfers.start_download(order, access),
                Order::Fetch(order) => self.transfers.start_fetch(order, access),
                Order::Gif(order) => self.transfers.start_gif_fetch(order, access),
                Order::Photo(server, avatar) => {
                    self.transfers.start_photo_fetch((server, avatar), access);
                }
                Order::Theme(order) => self.transfers.start_theme_fetch(order, access),
            }
        }
    }

    /// Stops the uploads of a send and cancels those the server granted.
    pub(super) fn cancel_uploads(
        &mut self,
        server: ServerId,
        send: SendId,
        uploads: Vec<UploadId>,
    ) {
        self.transfers.cancel(send);
        for upload_id in uploads {
            let message = ClientMessage::Files(FileRequest::CancelUpload { upload_id });
            self.request(server, message, Purpose::CancelUpload);
        }
    }
}
