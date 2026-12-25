//! Server added to the list and what the interface keeps of it: displayed
//! channel, chat or call, history pages requested.

use std::collections::HashSet;

use disvoice_protocol::ChannelId;

use super::super::command::{Command, Origin};
use super::AppModel;
use super::navigation::Pane;
use super::video_admin::LimitChanges;
use crate::connection::ConnectRequest;
use crate::server_list::SavedServer;
use crate::servers::{ConnectionStatus, ServerId};

/// Added server and what the interface keeps of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) id: ServerId,
    pub(crate) saved: SavedServer,
    pub(crate) status: ConnectionStatus,
    /// Channel displayed on this server.
    pub(crate) channel: Option<ChannelId>,
    /// Chat or call view, when this channel is the voice one is in (F184).
    pub(crate) pane: Pane,
    /// Channels whose first history page was requested since the
    /// last synchronization.
    pub(super) fetched: HashSet<ChannelId>,
    /// Channels for which a history page is awaited.
    pub(crate) loading: HashSet<ChannelId>,
    /// Limits of the videos I changed and that are not answered yet (F475).
    pub(super) limits: LimitChanges,
}

impl Slot {
    /// Connected and synchronized: requests possible.
    pub(crate) fn is_online(&self) -> bool {
        self.status == ConnectionStatus::Connected
    }

    pub(super) fn new(id: ServerId, saved: SavedServer, status: ConnectionStatus) -> Self {
        Self {
            id,
            saved,
            status,
            channel: None,
            pane: Pane::Chat,
            fetched: HashSet::new(),
            loading: HashSet::new(),
            limits: LimitChanges::default(),
        }
    }
}

impl AppModel {
    /// Connections to open at launch: all registered servers,
    /// without a typed password; the manager sends the kept one (F130),
    /// and it is asked again if the server refuses it (F131).
    pub(crate) fn start(&self) -> Vec<Command> {
        self.saved
            .iter()
            .map(|saved| Command::Connect {
                request: ConnectRequest {
                    address: saved.address.clone(),
                    nickname: saved.nickname.clone(),
                    password: None,
                },
                origin: Origin::Saved,
                pin: None,
            })
            .collect()
    }

    pub(crate) fn slot(&self, id: ServerId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    pub(super) fn slot_mut(&mut self, id: ServerId) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }
}
