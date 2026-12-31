//! What a session sees of a connected user (F284 to F286): pure logic, the
//! only place that decides whether a user is hidden from a session and which
//! status it is shown. Every list, announcement and answer that tells a
//! session who is connected goes through `presence`.

use disvoice_protocol::{OnlineUser, ProfileEvent, ServerMessage, Status, UserId};

/// Who looks at a connected user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watcher {
    /// The user themselves.
    Itself,
    /// Any other session, admins included (S5).
    Other,
}

impl Watcher {
    /// `watcher` looking at `watched`.
    pub(crate) fn of(watcher: UserId, watched: UserId) -> Self {
        if watcher == watched {
            Watcher::Itself
        } else {
            Watcher::Other
        }
    }
}

/// What a watcher sees of a connected user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// Seen as offline.
    Hidden,
    /// Seen as connected, with this status.
    Shown(Status),
}

/// Presence of a connected user of this `status`, seated in voice or not,
/// for `watcher`: always shown to themselves with their own status; an
/// invisible user is hidden from the others, except in voice where they are
/// shown `online` (S4). Exhaustive and without wildcard: a new status forces
/// a decision here.
pub(crate) fn presence(status: Status, in_voice: bool, watcher: Watcher) -> Presence {
    match (watcher, status) {
        (Watcher::Itself, status) => Presence::Shown(status),
        (Watcher::Other, Status::Invisible) if in_voice => Presence::Shown(Status::Online),
        (Watcher::Other, Status::Invisible) => Presence::Hidden,
        (Watcher::Other, status @ (Status::Online | Status::Away | Status::DoNotDisturb)) => {
            Presence::Shown(status)
        }
    }
}

/// Are the comings and goings under this status noted, in the database and in
/// the logs (F586)? Not when the others see such a user as offline; voice
/// changes nothing to it: an invisible user seen there is not noted either.
pub(crate) fn noted(status: Status) -> bool {
    presence(status, false, Watcher::Other) != Presence::Hidden
}

/// `user` as `seen` shows them; `None` when hidden.
pub(crate) fn shown_user(user: &OnlineUser, seen: Presence) -> Option<OnlineUser> {
    match seen {
        Presence::Hidden => None,
        Presence::Shown(status) => Some(OnlineUser {
            status,
            ..user.clone()
        }),
    }
}

/// Announcement to the other sessions when what they see of `user` goes
/// from `before` to `after`: `user_connected` when they start seeing them,
/// `user_disconnected` when they stop, `status_changed` when only the status
/// shown changes, nothing otherwise.
pub(crate) fn announcement(
    user: &OnlineUser,
    before: Presence,
    after: Presence,
) -> Option<ServerMessage> {
    let user_id = user.user_id;
    match (before, after) {
        (Presence::Hidden, Presence::Hidden) => None,
        (Presence::Hidden, Presence::Shown(_)) => {
            shown_user(user, after).map(|user| ServerMessage::UserConnected { user })
        }
        (Presence::Shown(_), Presence::Hidden) => Some(ServerMessage::UserDisconnected { user_id }),
        (Presence::Shown(old), Presence::Shown(status)) => {
            (old != status).then_some(ServerMessage::Profile(ProfileEvent::StatusChanged {
                user_id,
                status,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::rights::fixtures::{Rank, standing_of};
    use disvoice_protocol::Nickname;

    use super::*;

    const ALL: [Status; 4] = [
        Status::Online,
        Status::Away,
        Status::DoNotDisturb,
        Status::Invisible,
    ];

    #[test]
    fn a_user_always_sees_their_own_status() {
        for status in ALL {
            for in_voice in [false, true] {
                let seen = presence(status, in_voice, Watcher::Itself);
                assert_eq!(seen, Presence::Shown(status), "{status:?} {in_voice}");
            }
        }
    }

    #[test]
    fn others_see_every_status_but_invisible() {
        for status in [Status::Online, Status::Away, Status::DoNotDisturb] {
            for in_voice in [false, true] {
                let seen = presence(status, in_voice, Watcher::Other);
                assert_eq!(seen, Presence::Shown(status), "{status:?} {in_voice}");
            }
        }
    }

    #[test]
    fn an_invisible_user_is_hidden_except_in_voice_where_they_are_online() {
        let hidden = presence(Status::Invisible, false, Watcher::Other);
        assert_eq!(hidden, Presence::Hidden);
        let in_voice = presence(Status::Invisible, true, Watcher::Other);
        assert_eq!(in_voice, Presence::Shown(Status::Online));
    }

    #[test]
    fn the_watcher_is_the_user_or_another() {
        let (one, two) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
        assert_eq!(Watcher::of(one, one), Watcher::Itself);
        assert_eq!(Watcher::of(one, two), Watcher::Other);
    }

    fn alice() -> OnlineUser {
        OnlineUser {
            user_id: UserId::new(1).unwrap(),
            nickname: Nickname::new("alice").unwrap(),
            standing: standing_of(Rank::Member),
            status: Status::Invisible,
            avatar: None,
        }
    }

    #[test]
    fn announcements_follow_what_the_others_see() {
        let user = alice();
        let user_id = user.user_id;
        let (hidden, online, away) = (
            Presence::Hidden,
            Presence::Shown(Status::Online),
            Presence::Shown(Status::Away),
        );
        assert_eq!(announcement(&user, hidden, hidden), None);
        assert_eq!(announcement(&user, online, online), None);
        let connected = OnlineUser {
            status: Status::Online,
            ..alice()
        };
        assert_eq!(
            announcement(&user, hidden, online),
            Some(ServerMessage::UserConnected { user: connected })
        );
        assert_eq!(
            announcement(&user, away, hidden),
            Some(ServerMessage::UserDisconnected { user_id })
        );
        let changed = ProfileEvent::StatusChanged {
            user_id,
            status: Status::Away,
        };
        assert_eq!(
            announcement(&user, online, away),
            Some(ServerMessage::Profile(changed))
        );
        assert_eq!(shown_user(&user, hidden), None);
    }
}
