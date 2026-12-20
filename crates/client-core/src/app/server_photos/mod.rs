//! The picture of each server of the list (F363, F364), pure logic: the
//! last one received from each server is kept, in memory by its address
//! and on the disk ([`disk`]), so that a server not connected still shows
//! it; once connected, the server's word replaces it or erases it. A
//! picture is fetched only when the pictures are shown and the file
//! session of its server is open; a fetch that failed is not asked again
//! before the next session of its server. Nothing here reads the disk or
//! the network: the changes say what to do.

pub(crate) mod disk;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::AvatarId;

use crate::address::ServerAddress;
use crate::servers::ServerId;

/// A picture kept: its identifier on the server, and its encoded bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) avatar: AvatarId,
    pub(crate) bytes: Arc<[u8]>,
}

/// What to do after a change: fetch or stop fetching, write or erase the
/// copy on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerPhotoChange {
    /// `GET /avatars/<id>` on this server.
    Fetch(ServerId, AvatarId),
    /// Stop that fetch.
    Cancel(ServerId, AvatarId),
    /// Write or erase the copy on the disk.
    Disk(DiskChange),
}

/// A change of the copy on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DiskChange {
    /// Write this picture as the last one of the server at this address.
    Save(ServerAddress, Kept),
    /// Erase the picture of the server at this address.
    Forget(ServerAddress),
}

/// A connected server, as a pass reads it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Served<'a> {
    pub(crate) server: ServerId,
    pub(crate) address: &'a ServerAddress,
    /// Its picture, as it says it; `None` also when it disables it.
    pub(crate) photo: Option<&'a AvatarId>,
    /// Is its file session open?
    pub(crate) open: bool,
}

/// The pictures of the servers, all together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ServerPhotos {
    kept: HashMap<ServerAddress, Kept>,
    /// Fetches on their way, by server.
    asked: HashMap<ServerId, AvatarId>,
    /// Fetches that failed, until the next session of their server.
    failed: Vec<(ServerId, AvatarId)>,
}

impl ServerPhotos {
    /// The pictures read from the disk at launch.
    pub(crate) fn loaded(kept: HashMap<ServerAddress, Kept>) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    /// The picture kept for the server at `address`.
    pub(crate) fn kept(&self, address: &ServerAddress) -> Option<&Kept> {
        self.kept.get(address)
    }

    /// The connected servers say their picture: a picture they no longer
    /// have, or replaced, leaves memory and disk; the new one is fetched
    /// when `fetch` (pictures shown) and its file session is open. A fetch
    /// of a server no longer connected, or no longer wanted, stops.
    pub(crate) fn settle(&mut self, served: &[Served<'_>], fetch: bool) -> Vec<ServerPhotoChange> {
        let mut changes = Vec::new();
        let wanted: Vec<(ServerId, Option<&AvatarId>)> = served
            .iter()
            .map(|at| (at.server, at.photo.filter(|_| fetch)))
            .collect();
        self.asked.retain(|server, avatar| {
            let keep = wanted.contains(&(*server, Some(&*avatar)));
            if !keep {
                changes.push(ServerPhotoChange::Cancel(*server, avatar.clone()));
            }
            keep
        });
        for at in served {
            let stale = self
                .kept
                .get(at.address)
                .is_some_and(|kept| Some(&kept.avatar) != at.photo);
            if stale {
                self.kept.remove(at.address);
                changes.push(ServerPhotoChange::Disk(DiskChange::Forget(
                    at.address.clone(),
                )));
            }
            if let Some(avatar) = at.photo
                && fetch
                && at.open
                && !self.kept.contains_key(at.address)
                && !self.asked.contains_key(&at.server)
                && !self.failed.contains(&(at.server, avatar.clone()))
            {
                self.asked.insert(at.server, avatar.clone());
                changes.push(ServerPhotoChange::Fetch(at.server, avatar.clone()));
            }
        }
        changes
    }

    /// Is this picture of `server` awaited?
    pub(crate) fn awaits(&self, server: ServerId, avatar: &AvatarId) -> bool {
        self.asked.get(&server) == Some(avatar)
    }

    /// The bytes of an awaited picture arrived: kept, and written as the
    /// last picture of the server at `address`.
    pub(crate) fn arrived(
        &mut self,
        (server, address): (ServerId, &ServerAddress),
        avatar: &AvatarId,
        bytes: Arc<[u8]>,
    ) -> Vec<ServerPhotoChange> {
        if !self.awaits(server, avatar) {
            return Vec::new();
        }
        self.asked.remove(&server);
        let kept = Kept {
            avatar: avatar.clone(),
            bytes,
        };
        self.kept.insert(address.clone(), kept.clone());
        vec![ServerPhotoChange::Disk(DiskChange::Save(
            address.clone(),
            kept,
        ))]
    }

    /// An awaited fetch failed, or brought something that is not a
    /// picture: initials until the next session of its server.
    pub(crate) fn failed(&mut self, server: ServerId, avatar: &AvatarId) {
        if self.awaits(server, avatar) {
            self.asked.remove(&server);
            self.failed.push((server, avatar.clone()));
        }
    }

    /// A new session of `server`: what failed may be asked again.
    pub(crate) fn session_began(&mut self, server: ServerId) {
        self.failed.retain(|(at, _)| *at != server);
    }

    /// The server at `address` leaves the list: its picture is forgotten,
    /// in memory and on the disk, and its fetch stops.
    pub(crate) fn forget(
        &mut self,
        server: ServerId,
        address: &ServerAddress,
    ) -> Vec<ServerPhotoChange> {
        let mut changes = Vec::new();
        if let Some(avatar) = self.asked.remove(&server) {
            changes.push(ServerPhotoChange::Cancel(server, avatar));
        }
        self.failed.retain(|(at, _)| *at != server);
        self.kept.remove(address);
        changes.push(ServerPhotoChange::Disk(DiskChange::Forget(address.clone())));
        changes
    }
}
