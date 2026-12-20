//! The pictures of the servers' tiles (F363, F364): after each action and
//! event, what the connected servers say of their picture is compared
//! with the pictures kept ([`ServerPhotos`]); a new one is fetched by
//! `GET /avatars/<id>` through the transfers of the engine, then written
//! on the disk. This is the one place that decides which picture a tile
//! shows: none while "Hide pictures" is ticked, the server's own once
//! connected, the last one kept otherwise.

use std::sync::Arc;

use disvoice_protocol::AvatarId;

use super::super::super::command::Command;
use super::super::super::interface_prefs::ProfilePhotos;
use super::super::super::server_photos::{Served, ServerPhotoChange};
use super::super::super::states::ServerStates;
use super::super::photos::PhotoKey;
use super::super::transfers::TransferEvent;
use super::super::{AppModel, Slot};
use crate::files::display::photo_fits;
use crate::files::photos::PhotoChange;
use crate::servers::ServerId;
use crate::state::ServerState;

impl AppModel {
    /// The pictures of the servers follow what the connected ones say;
    /// one is fetched only while the pictures are shown (F364). The dialog
    /// closes if its picture can no longer be changed.
    pub(in super::super) fn settle_server_photos(
        &mut self,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.settle_server_photo_dialog(states);
        let fetch = self.interface.profile_photos == ProfilePhotos::Shown;
        let served: Vec<Served<'_>> = self
            .slots
            .iter()
            .filter(|slot| slot.is_online())
            .filter_map(|slot| {
                let state = states.state(slot.id)?;
                Some(Served {
                    server: slot.id,
                    address: &slot.saved.address,
                    photo: state.server_photo(),
                    open: states.files_open(slot.id),
                })
            })
            .collect();
        orders(self.server_photos.settle(&served, fetch))
    }

    /// The server leaves the list: its picture is forgotten (F363).
    pub(in super::super) fn forget_server_photo(&mut self, slot: &Slot) -> Vec<Command> {
        orders(self.server_photos.forget(slot.id, &slot.saved.address))
    }

    /// The fetch of a picture of a server; any other transfer is handed
    /// back.
    pub(super) fn server_photo_fetch(
        &mut self,
        event: TransferEvent,
    ) -> Result<Vec<Command>, TransferEvent> {
        match event {
            TransferEvent::PhotoFetched {
                server,
                avatar,
                bytes,
            } if self.server_photos.awaits(server, &avatar) => {
                Ok(self.server_photo_fetched(server, &avatar, bytes))
            }
            TransferEvent::PhotoFetchFailed { server, avatar, .. }
                if self.server_photos.awaits(server, &avatar) =>
            {
                self.server_photos.failed(server, &avatar);
                Ok(Vec::new())
            }
            other => Err(other),
        }
    }

    /// The bytes of a picture of a server arrived: kept and written, if
    /// they are a picture a tile can show.
    fn server_photo_fetched(
        &mut self,
        server: ServerId,
        avatar: &AvatarId,
        bytes: Arc<[u8]>,
    ) -> Vec<Command> {
        let Some(address) = self.slot(server).map(|slot| slot.saved.address.clone()) else {
            self.server_photos.failed(server, avatar);
            return Vec::new();
        };
        if !photo_fits(&bytes) {
            tracing::info!("server picture refused: not a picture a tile may show");
            self.server_photos.failed(server, avatar);
            return Vec::new();
        }
        orders(
            self.server_photos
                .arrived((server, &address), avatar, bytes),
        )
    }

    /// The picture the tile of `slot` shows (F363, F364): none while the
    /// pictures are hidden; connected (`state` given and the slot
    /// online), only the one the server says; otherwise the last one kept.
    pub(crate) fn server_photo_key(
        &self,
        slot: &Slot,
        state: Option<&ServerState>,
    ) -> Option<PhotoKey> {
        if self.interface.profile_photos == ProfilePhotos::Hidden {
            return None;
        }
        let kept = self.server_photos.kept(&slot.saved.address)?;
        if let Some(state) = state.filter(|_| slot.is_online())
            && state.server_photo() != Some(&kept.avatar)
        {
            return None;
        }
        Some(PhotoKey::server(slot.id, &kept.avatar))
    }

    /// The pictures of the servers of the list, by key, for the screen's
    /// picture cache; none while they are hidden.
    pub(crate) fn server_photo_bytes(&self) -> Vec<(PhotoKey, Arc<[u8]>)> {
        if self.interface.profile_photos == ProfilePhotos::Hidden {
            return Vec::new();
        }
        self.slots
            .iter()
            .filter_map(|slot| {
                let kept = self.server_photos.kept(&slot.saved.address)?;
                let key = PhotoKey::server(slot.id, &kept.avatar);
                Some((key, Arc::clone(&kept.bytes)))
            })
            .collect()
    }
}

/// The changes, as commands: fetches for the engine, files for the disk.
fn orders(changes: Vec<ServerPhotoChange>) -> Vec<Command> {
    changes
        .into_iter()
        .map(|change| match change {
            ServerPhotoChange::Fetch(server, avatar) => {
                Command::Photo(PhotoChange::Fetch(server, avatar))
            }
            ServerPhotoChange::Cancel(server, avatar) => {
                Command::Photo(PhotoChange::Cancel(server, avatar))
            }
            ServerPhotoChange::Disk(change) => Command::ServerPhotoDisk(change),
        })
        .collect()
}
