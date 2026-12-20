//! Actions of "Amis en ligne" on the home (F372 to F375). A click on « en
//! vocal dans {salon} » is [`super::Intent::JoinFromHome`], as for a card.

use super::member_card::{CardAnchor, CardTarget};
use crate::servers::ServerId;

/// Action on "Amis en ligne".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FriendsIntent {
    /// Click on a member: the server opens on our direct message (F322);
    /// direct messages disabled or the opening refused, their card opens
    /// near the click instead (F375).
    Open(CardTarget, CardAnchor),
    /// « Voir tout ({n}) » of a server: the rest of its members unfold.
    ShowAll(ServerId),
}
