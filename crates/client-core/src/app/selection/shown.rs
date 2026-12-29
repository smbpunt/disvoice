//! The thread a selection is made in (F560): which channel of which server,
//! and its messages.

use std::sync::Arc;

use disvoice_protocol::ChannelId;

use crate::app::view::{AppView, MainView, MessageView};
use crate::servers::ServerId;

/// Thread shown by a screen: a channel or a direct message of a server.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownThread {
    pub(crate) server: ServerId,
    pub(crate) channel: ChannelId,
    pub(crate) messages: Arc<[MessageView]>,
}

impl ShownThread {
    /// The thread `view` shows, if it shows one.
    pub fn of(view: &AppView) -> Option<Self> {
        let MainView::Server(server) = &view.main else {
            return None;
        };
        let chat = server.chat()?;
        Some(Self {
            server: server.id,
            channel: chat.id,
            messages: Arc::clone(&chat.messages),
        })
    }

    /// Its loaded messages, from the oldest to the most recent.
    pub fn messages(&self) -> &Arc<[MessageView]> {
        &self.messages
    }

    /// The same channel of the same server: two servers number their
    /// channels and their messages alike.
    pub(super) fn same_place(&self, other: &Self) -> bool {
        (self.server, self.channel) == (other.server, other.channel)
    }
}
