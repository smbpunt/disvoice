//! `direct_peers` of `welcome` and `view_refreshed` (F373): the 200
//! members with whom the session exchanged the most in their direct
//! message between two, groups ignored. None while direct messages are
//! disabled (F340).

use disvoice_protocol::{
    ConversationKind, DirectPeer, DirectPeers, ErrorCode, MAX_DIRECT_PEERS, PeerMessages, UserId,
};

use super::{features, run};
use crate::net::Context;
use crate::rights::direct;
use crate::storage::StoreError;

/// The peers of `user`, most messages first.
pub(crate) async fn peers_for(context: &Context, user: UserId) -> Result<DirectPeers, ErrorCode> {
    run(context, move |db| {
        if direct::enabled(features(db)?, ConversationKind::Direct).is_err() {
            return Ok(DirectPeers::default());
        }
        let rows = db.direct_peers(user, MAX_DIRECT_PEERS)?;
        Ok(peer_list(rows)?)
    })
    .await
}

/// The list as the protocol carries it, from rows already ordered and
/// bounded; a count beyond 2³²−1 is written as 2³²−1.
fn peer_list(rows: Vec<(UserId, u64)>) -> Result<DirectPeers, StoreError> {
    let ceiling = u64::from(u32::MAX);
    let peers = rows.into_iter().map(|(user_id, messages)| {
        let messages = PeerMessages::new(messages.min(ceiling));
        let messages = messages.map_err(|error| StoreError::Corrupt(error.to_string()))?;
        Ok(DirectPeer { user_id, messages })
    });
    let peers = peers.collect::<Result<Vec<_>, StoreError>>()?;
    DirectPeers::new(peers).map_err(|error| StoreError::Corrupt(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn counts_are_capped_and_kept_in_order() {
        let peers = peer_list(vec![(user(2), u64::MAX), (user(3), 1)]).unwrap();
        let counts: Vec<u64> = peers.as_slice().iter().map(|p| p.messages.get()).collect();
        assert_eq!(counts, [u64::from(u32::MAX), 1]);
    }

    #[test]
    fn an_empty_direct_message_is_no_peer() {
        assert!(peer_list(vec![(user(2), 0)]).is_err());
        assert_eq!(peer_list(Vec::new()).unwrap(), DirectPeers::default());
    }
}
