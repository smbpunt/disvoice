//! Call view (F181) and online members (F183), as the interface
//! draws them.

use disvoice_protocol::{ChannelId, UserId};

use super::{ParticipantView, ViewerView};
use crate::app::intent::{CardTarget, Intent};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;

/// Call view: the voice room one is in, its participants large
/// (F181), or small above the watched share (F185). The room's chat
/// opens through a button, which sends `Intent::SelectChannel(channel)`
/// (F184).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallView {
    /// Salon vocal.
    pub channel: ChannelId,
    /// Room name.
    pub title: String,
    /// Nombre de participants.
    pub count: String,
    /// Participants, with the ring of who speaks, the microphone and headset
    /// pictograms and the state under the name; a click opens the card.
    pub participants: Vec<ParticipantView>,
    /// Share watched in the call view (F185): it takes the place of the
    /// avatars, which go small above. Absent: avatars large.
    pub share: Option<CallShareView>,
}

/// Share watched in the call view (F185), with what is needed to
/// draw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallShareView {
    /// What takes the place of the avatars.
    pub stage: ShareStage,
    /// Title, state, volume and controls of the share (F122, F123, F154).
    pub viewer: ViewerView,
}

/// What takes the place of the avatars when a share is watched in the
/// call view (F185).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareStage {
    /// The share's image.
    Video,
    /// The image is fullscreen (F154): a reminder in its place.
    Fullscreen,
    /// A blocking window, a panel or the source picker covers
    /// the main window: the image's place stays empty.
    Covered,
}

/// Online members column (F183). The protocol does not give the
/// offline members: they are not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembersView {
    /// « En ligne · {n} ».
    pub title: String,
    /// Membres en ligne, par pseudo.
    pub members: Vec<MemberView>,
}

/// Membre en ligne (F183).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberView {
    /// User.
    pub user: UserId,
    /// Their card, opened by a click (F306).
    pub card: CardTarget,
    /// Nickname.
    pub name: String,
    /// Initials and tint of their avatar (F160).
    pub monogram: Monogram,
    /// Their picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// "In voice · {room}" if they are in a voice room.
    pub activity: Option<String>,
    /// Status shown by their badge (F285): the one the server gives, mine
    /// being my status of the moment ("Invisible" only for me).
    pub status: disvoice_protocol::Status,
    /// The menu of a right click, to the manager of a displayed group
    /// (F380); `None` for anyone else, and on myself.
    pub menu: Option<MemberMenuView>,
}

/// The menu of a participant of a group (F380).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberMenuView {
    /// The right click on the participant.
    pub open: Intent,
    /// « Retirer du groupe », while the menu is open on them.
    pub remove: Option<(String, Intent)>,
}
