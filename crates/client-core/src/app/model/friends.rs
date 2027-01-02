//! "Amis en ligne" of the home, model side (F372 to F375): who is listed
//! for a server and in which order, « Voir tout », and the click on a
//! member, which opens our direct message or, refused, their card. The
//! order is [`sorted`], a pure function.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use disvoice_protocol::{
    ClientMessage, ConversationKind, DirectRequest, ErrorCode, OnlineUser, ServerMessage, Status,
};

use super::super::command::{Asked, Command};
use super::super::intent::{CardAnchor, CardTarget, FriendsIntent, MemberCardIntent};
use super::super::states::ServerStates;
use super::{AppModel, Screen};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// Members shown per server before « Voir tout ({n}) » (F375).
pub(crate) const SHOWN_FRIENDS: usize = 10;

/// What "Amis en ligne" keeps: the servers unfolded by « Voir tout »,
/// forgotten on returning to the home.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FriendsMemory {
    pub(crate) expanded: BTreeSet<ServerId>,
}

/// A member of "Amis en ligne", with the messages of our direct message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Friend<'a> {
    /// The member, as the online list gives them.
    pub(crate) user: &'a OnlineUser,
    /// Messages in our direct message; 0: none (F373).
    pub(crate) messages: u64,
}

/// F373: by messages of our direct message, the most first, then by
/// nickname without case or accents; those without a direct message come
/// after, by nickname. The identifier breaks the last ties.
pub(crate) fn sorted(mut friends: Vec<Friend<'_>>) -> Vec<Friend<'_>> {
    friends.sort_by_cached_key(|friend| {
        (
            Reverse(friend.messages),
            disvoice_text::fold(friend.user.nickname.as_str()),
            friend.user.user_id,
        )
    });
    friends
}

/// Does "Amis en ligne" list a member of this status (F372)? Never an
/// Invisible (F286).
fn listed(status: Status) -> bool {
    match status {
        Status::Online | Status::Away | Status::DoNotDisturb | Status::Unknown => true,
        Status::Invisible => false,
    }
}

/// The other members I see online on `state`, in the order of F373; nobody
/// without the right to see them and to write to them (F375, F603).
fn friends_of(state: &ServerState) -> Vec<Friend<'_>> {
    if !state.may(ServerRight::SeeMembers) {
        return Vec::new();
    }
    let me = state.user_id();
    let friends = state
        .users()
        .iter()
        .filter(|user| user.user_id != me && listed(user.status))
        .map(|user| Friend {
            user,
            messages: state.peer_messages(user.user_id),
        })
        .collect();
    sorted(friends)
}

impl AppModel {
    /// The members of `server` shown now, 10 or all once unfolded, and
    /// how many there are (F375).
    pub(crate) fn shown_friends<'a>(
        &self,
        server: ServerId,
        state: &'a ServerState,
    ) -> (Vec<Friend<'a>>, usize) {
        let mut friends = friends_of(state);
        let all = friends.len();
        if !self.friends.expanded.contains(&server) {
            friends.truncate(SHOWN_FRIENDS);
        }
        (friends, all)
    }

    /// Actions of "Amis en ligne".
    pub(super) fn friends_intent(
        &mut self,
        action: FriendsIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            FriendsIntent::ShowAll(server) => {
                self.friends.expanded.insert(server);
                Vec::new()
            }
            FriendsIntent::Open(target, anchor) => self.open_friend(target, anchor, states),
        }
    }

    /// Click on a member (F375): `open_direct`, or their card when the
    /// server does not serve direct messages.
    fn open_friend(
        &mut self,
        target: CardTarget,
        anchor: CardAnchor,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(target.server) else {
            return Vec::new();
        };
        let writes = state.may(ServerRight::SeeMembers);
        if !writes || !self.connected(states).contains(&target.server) {
            return Vec::new();
        }
        if !state.serves(ConversationKind::Direct) {
            return self.member_card_intent(MemberCardIntent::Open(target, anchor), states);
        }
        vec![Command::Ask {
            server: target.server,
            message: ClientMessage::Direct(DirectRequest::OpenDirect {
                user_id: target.user,
            }),
            asked: Asked::FriendDirect(target, anchor),
        }]
    }

    /// Answer of the `open_direct` of a click on a member: the server
    /// opens on our direct message; « MP impossible. », whatever its
    /// reason, or direct messages disabled meanwhile: their card opens
    /// instead (F375), if the home is still shown with nothing open.
    pub(super) fn friend_direct_answered(
        &mut self,
        (target, anchor): (CardTarget, CardAnchor),
        result: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match result {
            Err(RequestError::Rejected(
                ErrorCode::DirectUnavailable | ErrorCode::DirectMessagesDisabled,
            )) => {
                // Late: the card replaces nothing opened or shown since.
                let home = matches!(self.screen, Screen::Home);
                if home && self.panel.is_none() && self.modals.front().is_none() {
                    self.member_card_intent(MemberCardIntent::Open(target, anchor), states)
                } else {
                    Vec::new()
                }
            }
            other => self.direct_opened(target.server, other, states),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::state::Role;
    use disvoice_protocol::{Nickname, UserId};

    use super::*;

    fn online(id: u64, nickname: &str) -> OnlineUser {
        OnlineUser {
            user_id: UserId::new(id).unwrap(),
            nickname: Nickname::new(nickname).unwrap(),
            standing: crate::state::role::fixtures::standing(Role::Member),
            status: Status::Online,
            avatar: None,
        }
    }

    /// F373: messages first, the most first; then nickname without case
    /// or accents; without a direct message, after, by nickname.
    #[test]
    fn friends_are_sorted_by_messages_then_by_nickname() {
        let users = [
            online(1, "Zoé"),
            online(2, "Émile"),
            online(3, "bob"),
            online(4, "alice"),
            online(5, "eric"),
            online(6, "carl"),
        ];
        let messages = [0, 3, 12, 3, 3, 0];
        let friends = users
            .iter()
            .zip(messages)
            .map(|(user, messages)| Friend { user, messages })
            .collect();
        let names: Vec<&str> = sorted(friends)
            .iter()
            .map(|friend| friend.user.nickname.as_str())
            .collect();
        assert_eq!(names, ["bob", "alice", "Émile", "eric", "carl", "Zoé"]);
    }
}
