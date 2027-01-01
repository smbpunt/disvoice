//! What the requests answered to their sender alone are for.

/// What a request answered to its sender alone is for
/// ([`Command::Ask`](super::Command::Ask)): its answer comes back with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// A page of GIFs (F250), by its ticket.
    Gifs(u64),
    /// Storage figures, preview or cleanup (F255, F256, F258).
    Storage(super::super::model::storage::StorageAsk),
    /// Profile shown by the open card, by its ticket (F307).
    Profile(u64),
    /// My profile on the server of the "Profile" tab, by its ticket.
    MyProfile(u64),
    /// A page of my conversations (F323).
    Conversations,
    /// Our direct message, from a card or the member picker (F322, F378):
    /// shown on its answer.
    OpenDirect,
    /// Our direct message, from "Amis en ligne" (F375); refused: the card.
    FriendDirect(
        super::super::intent::CardTarget,
        super::super::intent::CardAnchor,
    ),
    /// A group created from the member picker (F318): shown on its answer.
    CreateGroup,
    /// Members searched by the member picker (F321), by its ticket.
    Members(u64),
    /// A page of the "Members" tab of the administration (F584), by its
    /// ticket.
    AdminMembers(u64),
    /// A page of the offline members who have the role whose settings are open
    /// (F592), by its ticket.
    RoleHolders(u64),
    /// My blocked members, for the "Profile" tab (F335), by its ticket.
    Blocked(u64),
    /// Theme of the server (F509), by its ticket.
    ServerTheme(u64),
    /// A launch (F514), by the number of its command: `playback_queued` or
    /// `playback_failed`, long after the `ack`.
    Launch(u64),
    /// A title searched for (F517), by the number of its command:
    /// `playback_search_results` or `playback_failed`, after the `ack`.
    Search(u64),
}
