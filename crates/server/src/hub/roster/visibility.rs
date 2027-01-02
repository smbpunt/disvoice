//! What a session sees of a connected user (F284 to F286, F602): pure logic,
//! the only place that decides whether a user is hidden from a session and which
//! status it is shown. How well the session knows the user comes from
//! `rights::acquaintance`. Every list, announcement and answer that tells a
//! session who is connected goes through `presence`.

use disvoice_protocol::{OnlineUser, ProfileEvent, ServerMessage, Status, UserId};

use crate::rights::Acquaintance;

/// Who looks at a connected user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watcher {
    /// The user themselves.
    Itself,
    /// Any other session, admins included (S5), which knows them so.
    Other(Acquaintance),
}

impl Watcher {
    /// `watcher`, who knows `watched` so, looking at them.
    pub(crate) fn of(watcher: UserId, watched: UserId, known: Acquaintance) -> Self {
        if watcher == watched {
            Watcher::Itself
        } else {
            Watcher::Other(known)
        }
    }

    /// How well they know the user.
    fn known(self) -> Acquaintance {
        match self {
            Self::Itself => Acquaintance::Known,
            Self::Other(known) => known,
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
/// shown `online` (S4). Whoever only sees them in voice always reads `online`,
/// and the others who do not know them see nobody (F602). Exhaustive and
/// without wildcard: a new status forces a decision here.
pub(crate) fn presence(status: Status, in_voice: bool, watcher: Watcher) -> Presence {
    match (watcher, status) {
        (Watcher::Itself, status) => Presence::Shown(status),
        (Watcher::Other(Acquaintance::Stranger | Acquaintance::Named), _) => Presence::Hidden,
        (Watcher::Other(Acquaintance::Present), _) => Presence::Shown(Status::Online),
        (Watcher::Other(Acquaintance::Known), Status::Invisible) if in_voice => {
            Presence::Shown(Status::Online)
        }
        (Watcher::Other(Acquaintance::Known), Status::Invisible | Status::Unknown) => {
            Presence::Hidden
        }
        (
            Watcher::Other(Acquaintance::Known),
            status @ (Status::Online | Status::Away | Status::DoNotDisturb),
        ) => Presence::Shown(status),
    }
}

/// Whoever sees the members: what they see is what is noted of a user.
pub(crate) const EVERYONE: Watcher = Watcher::Other(Acquaintance::Known);

/// Are the comings and goings under this status noted, in the database and in
/// the logs (F586)? Not when the others see such a user as offline; voice
/// changes nothing to it: an invisible user seen there is not noted either.
pub(crate) fn noted(status: Status) -> bool {
    presence(status, false, EVERYONE) != Presence::Hidden
}

/// `user` as `watcher`, who sees them so, reads them; `None` when hidden.
pub(crate) fn shown_user(
    user: &OnlineUser,
    watcher: Watcher,
    seen: Presence,
) -> Option<OnlineUser> {
    match seen {
        Presence::Hidden => None,
        Presence::Shown(status) => Some(OnlineUser {
            user_id: user.user_id,
            nickname: user.nickname.clone(),
            standing: watcher.known().standing(&user.standing)?,
            status,
            avatar: user.avatar.clone(),
        }),
    }
}

/// Announcement to `watcher` when what they see of `user` goes from `before`
/// to `after`: `user_connected` when they start seeing them,
/// `user_disconnected` when they stop, `status_changed` when only the status
/// shown changes, nothing otherwise.
pub(crate) fn announcement(
    user: &OnlineUser,
    watcher: Watcher,
    (before, after): (Presence, Presence),
) -> Option<ServerMessage> {
    let user_id = user.user_id;
    match (before, after) {
        (Presence::Hidden, Presence::Hidden) => None,
        (Presence::Hidden, Presence::Shown(_)) => {
            shown_user(user, watcher, after).map(|user| ServerMessage::UserConnected { user })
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
                let seen = presence(status, in_voice, EVERYONE);
                assert_eq!(seen, Presence::Shown(status), "{status:?} {in_voice}");
            }
        }
    }

    #[test]
    fn an_invisible_user_is_hidden_except_in_voice_where_they_are_online() {
        let hidden = presence(Status::Invisible, false, EVERYONE);
        assert_eq!(hidden, Presence::Hidden);
        let in_voice = presence(Status::Invisible, true, EVERYONE);
        assert_eq!(in_voice, Presence::Shown(Status::Online));
    }

    #[test]
    fn the_watcher_is_the_user_or_another() {
        let (one, two) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
        let known = Acquaintance::Known;
        assert_eq!(Watcher::of(one, one, known), Watcher::Itself);
        assert_eq!(Watcher::of(one, two, known), EVERYONE);
    }

    /// F602: whoever only meets someone in voice reads `online`, whatever the
    /// status; the others see nobody, in voice or not.
    #[test]
    fn a_visitor_reads_no_status_but_that_of_the_staff() {
        for status in ALL {
            for in_voice in [false, true] {
                let seen = |known| presence(status, in_voice, Watcher::Other(known));
                let online = Presence::Shown(Status::Online);
                assert_eq!(seen(Acquaintance::Present), online, "{status:?}");
                assert_eq!(seen(Acquaintance::Named), Presence::Hidden);
                assert_eq!(seen(Acquaintance::Stranger), Presence::Hidden);
            }
        }
    }

    /// F602: the role shown with the name, and nothing of what protects them.
    #[test]
    fn someone_met_in_voice_shows_one_role() {
        let admin = OnlineUser {
            standing: standing_of(Rank::Admin),
            ..alice()
        };
        let met = Watcher::Other(Acquaintance::Present);
        let shown = shown_user(&admin, met, Presence::Shown(Status::Online)).unwrap();
        assert_eq!(shown.status, Status::Online);
        assert_eq!(shown.standing.roles, admin.standing.roles);
        assert!(shown.standing.protections.as_slice().is_empty());
        assert!(!admin.standing.protections.as_slice().is_empty());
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
        assert_eq!(announcement(&user, EVERYONE, (hidden, hidden)), None);
        assert_eq!(announcement(&user, EVERYONE, (online, online)), None);
        let connected = OnlineUser {
            status: Status::Online,
            ..alice()
        };
        assert_eq!(
            announcement(&user, EVERYONE, (hidden, online)),
            Some(ServerMessage::UserConnected { user: connected })
        );
        assert_eq!(
            announcement(&user, EVERYONE, (away, hidden)),
            Some(ServerMessage::UserDisconnected { user_id })
        );
        let changed = ProfileEvent::StatusChanged {
            user_id,
            status: Status::Away,
        };
        assert_eq!(
            announcement(&user, EVERYONE, (online, away)),
            Some(ServerMessage::Profile(changed))
        );
        assert_eq!(shown_user(&user, EVERYONE, hidden), None);
    }
}
