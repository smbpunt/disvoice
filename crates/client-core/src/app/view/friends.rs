//! "Amis en ligne" of the home, as drawn (F372 to F375): one group per
//! connected server where someone else is online, in the order of the
//! list, its members in the order the model gives.

use disvoice_protocol::{ChannelKind, Status, UserId};

use super::super::intent::{CardTarget, FriendsIntent, Intent};
use super::super::model::AppModel;
use super::super::model::friends::Friend;
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use crate::app::PhotoKey;
use crate::i18n::{FriendsLabel, FriendsText, Lang};
use crate::servers::ServerId;
use crate::state::ServerState;

/// The section « Amis en ligne »; absent with nobody anywhere (F372).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendsView {
    /// « Amis en ligne ».
    pub title: String,
    /// The servers where someone else is online, in the order of the list.
    pub servers: Vec<FriendsServerView>,
}

/// The members of one server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendsServerView {
    /// Server.
    pub server: ServerId,
    /// Its name.
    pub name: String,
    /// Its members shown: 10, or all once unfolded (F375).
    pub friends: Vec<FriendView>,
    /// « Voir tout ({n}) » while some are hidden; a click sends
    /// [`FriendsIntent::ShowAll`].
    pub see_all: Option<String>,
}

/// A member; a click sends `open`, with the point of the click for a
/// card (F375).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendView {
    /// The member on their server, for [`FriendsIntent::Open`].
    pub target: CardTarget,
    /// Initials and tint (F160).
    pub monogram: Monogram,
    /// The member, for the element ids of the interface.
    pub user: UserId,
    /// Picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// Nickname on this server.
    pub name: String,
    /// Badge of their status (F285).
    pub status: Status,
    /// « en vocal dans {salon} », in a room I see (F374).
    pub voice: Option<FriendVoiceView>,
}

/// « en vocal dans {salon} »; a click opens the server and joins the room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendVoiceView {
    /// The text.
    pub text: String,
    /// [`Intent::JoinFromHome`].
    pub join: Intent,
}

impl FriendView {
    /// What a click on the member sends, from the point of the click.
    pub fn open(&self, anchor: super::super::intent::CardAnchor) -> Intent {
        Intent::Friends(FriendsIntent::Open(self.target, anchor))
    }
}

/// The section, or `None` when nobody else is online anywhere.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<FriendsView> {
    let lang = model.lang();
    let servers: Vec<FriendsServerView> = model
        .connected(states)
        .into_iter()
        .filter_map(|server| server_view(model, server, states.state(server)?, lang))
        .collect();
    (!servers.is_empty()).then(|| FriendsView {
        title: FriendsLabel::Title.text(lang).to_owned(),
        servers,
    })
}

/// One server, unless I am alone online on it.
fn server_view(
    model: &AppModel,
    server: ServerId,
    state: &ServerState,
    lang: Lang,
) -> Option<FriendsServerView> {
    let (shown, all) = model.shown_friends(server, state);
    if shown.is_empty() {
        return None;
    }
    Some(FriendsServerView {
        server,
        name: state.name().to_string(),
        see_all: (shown.len() < all).then(|| FriendsText::SeeAll(all).text(lang)),
        friends: shown
            .iter()
            .map(|friend| friend_view(model, (server, state), *friend, lang))
            .collect(),
    })
}

fn friend_view(
    model: &AppModel,
    (server, state): (ServerId, &ServerState),
    friend: Friend<'_>,
    lang: Lang,
) -> FriendView {
    let user = friend.user.user_id;
    let name = friend.user.nickname.to_string();
    FriendView {
        target: CardTarget::new(server, user),
        user,
        monogram: Monogram::of(&name),
        photo: model.photo_key(state, (server, user), None),
        name,
        status: friend.user.status,
        voice: voice(server, state, user, lang),
    }
}

/// The voice room of `user`, if it is one I see (F374).
fn voice(
    server: ServerId,
    state: &ServerState,
    user: UserId,
    lang: Lang,
) -> Option<FriendVoiceView> {
    let room = state.channel(state.voice_channel_of(user)?)?;
    if !matches!(room.kind, ChannelKind::Voice { .. }) {
        return None;
    }
    Some(FriendVoiceView {
        text: FriendsText::InVoice(room.name.to_string()).text(lang),
        join: Intent::JoinFromHome(server, room.id),
    })
}
