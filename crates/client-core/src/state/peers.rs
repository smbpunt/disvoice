//! Messages in my direct message with each member (F373): read from
//! `direct_peers` of `welcome` and `view_refreshed`, then counted on the
//! messages created and deleted in a listed direct message, as the
//! protocol asks of the client. Groups do not count.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ConversationKind, DirectPeers, UserId};

use super::ServerState;

/// Messages in my direct message with each member; absent: none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Peers(HashMap<UserId, u64>);

impl Peers {
    /// Those the server gave.
    pub(super) fn new(peers: &DirectPeers) -> Self {
        Self(
            peers
                .as_slice()
                .iter()
                .map(|peer| (peer.user_id, peer.messages.get()))
                .collect(),
        )
    }
}

/// A message of a direct message, created or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Counted {
    /// One more.
    Created,
    /// One less.
    Deleted,
}

impl ServerState {
    /// Messages in my direct message with `user` (F373); 0: none.
    pub(crate) fn peer_messages(&self, user: UserId) -> u64 {
        self.peers.0.get(&user).copied().unwrap_or(0)
    }

    /// A message created or deleted in `place`: counted if it is a listed
    /// direct message.
    pub(super) fn count_peer(&mut self, place: ChannelId, change: Counted) {
        let Some(other) = self.direct_peer(place) else {
            return;
        };
        let count = self.peers.0.entry(other).or_insert(0);
        *count = match change {
            Counted::Created => count.saturating_add(1),
            Counted::Deleted => count.saturating_sub(1),
        };
        if *count == 0 {
            self.peers.0.remove(&other);
        }
    }

    /// The other member of the listed direct message `place`.
    fn direct_peer(&self, place: ChannelId) -> Option<UserId> {
        let conversation = self.conversations.get(place)?;
        if conversation.kind() != ConversationKind::Direct {
            return None;
        }
        conversation
            .others(self.me)
            .next()
            .map(|other| other.user_id)
    }
}
