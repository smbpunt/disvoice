//! Rights on the music and videos of a voice channel: who launches (F541),
//! who controls an entry (F522), whose player passes a refused video (F536),
//! who changes and follows their settings
//! (F542, F546). The only place that decides: `playback` asks the first at
//! each launch and after each change of role, right or switch, the others at
//! each request.

use disvoice_protocol::{
    ChannelId, ChannelKind, ErrorCode, FeatureState, PlaybackPolicy, Role, UserId,
};

use super::{Action, Denied, RightsTable, authorize, voice_channel};

/// Why a user cannot launch music or a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LaunchRefusal {
    /// Music and videos are switched off for the whole server (F542).
    #[error("music and videos are switched off")]
    Disabled,
    /// The right of the channel does not name this user (F541).
    #[error("the channel does not let this user launch")]
    Forbidden,
}

impl From<LaunchRefusal> for ErrorCode {
    fn from(refusal: LaunchRefusal) -> Self {
        match refusal {
            LaunchRefusal::Disabled => ErrorCode::InvalidState,
            LaunchRefusal::Forbidden => ErrorCode::Forbidden,
        }
    }
}

/// May a user of this role launch in a channel of this kind, while music and
/// videos are in `state` on the server? "Nobody" holds for the admins too; a
/// text channel plays nothing.
pub(crate) fn may_launch(
    role: Role,
    state: FeatureState,
    channel: ChannelKind,
) -> Result<(), LaunchRefusal> {
    match state {
        FeatureState::Enabled => {}
        FeatureState::Disabled => return Err(LaunchRefusal::Disabled),
    }
    let policy = match channel {
        ChannelKind::Voice { playback, .. } => playback,
        ChannelKind::Text => PlaybackPolicy::Nobody,
    };
    let allowed = match policy {
        PlaybackPolicy::Everyone => true,
        PlaybackPolicy::Admins => role == Role::Admin,
        PlaybackPolicy::Nobody => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(LaunchRefusal::Forbidden)
    }
}

/// May `caller`, of this role, control an entry asked for by `requester`
/// (pause, position, skip, removal, speed)? An admin always, from
/// outside the channel too; a member only from inside: what they asked for
/// themselves, or what someone who left the channel asked for. The requester
/// who comes back takes it over again. `seated` tells who is in the voice
/// channel of the entry now.
pub(crate) fn may_control(
    role: Role,
    caller: UserId,
    requester: UserId,
    seated: impl Fn(UserId) -> bool,
) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => seated(caller) && (caller == requester || !seated(requester)),
    }
}

/// Does someone of this role learn whether a voice channel exists, by asking
/// something about it from outside? A member is only told whether they are in
/// it.
pub(crate) fn learns_channels(role: Role) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => false,
    }
}

/// Does the player of `caller`, of this role, decide alone that a video
/// asked for by `requester` does not play (F536)? The others need everyone who
/// watches it.
pub(crate) fn passes_alone(role: Role, caller: UserId, requester: UserId) -> bool {
    role == Role::Admin || caller == requester
}

/// Stops the music or the videos of a channel, from outside it too (F524).
pub(crate) fn may_stop(role: Role) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => false,
    }
}

/// Changes the order of a queue, from outside its channel too (F562).
pub(crate) fn may_reorder(role: Role) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => false,
    }
}

/// Entries that wait and that someone may remove at once (F524).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clearing {
    /// All of them.
    All,
    /// Those they asked for.
    Own,
}

/// What may a caller of this role, `seated` or not in the voice channel, clear
/// of its queue (F524)? `None`: nothing.
pub(crate) fn may_clear(role: Role, seated: bool) -> Option<Clearing> {
    match role {
        Role::Admin => Some(Clearing::All),
        Role::Member => seated.then_some(Clearing::Own),
    }
}

/// Does someone of this role, `seated` or not in the voice channel, see its
/// queues (F543)? What plays is seen by whoever sees the channel
/// (`can_see_voice`).
pub(crate) fn sees_queue(role: Role, seated: bool) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => seated,
    }
}

/// Authorizes a caller of this role to switch music and videos on or off for
/// the server, and to read their status (F542, F546): admins only.
pub(crate) fn authorize_playback_settings(role: Role) -> Result<(), Denied> {
    authorize(role, Action::ManageServer)
}

/// Does a session of this role receive `playback_status` after each change
/// (F546)? The admins only.
pub(crate) fn sees_playback_status(role: Role) -> bool {
    authorize_playback_settings(role).is_ok()
}

/// Why a launch asked for by someone no longer stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LaunchLost {
    /// The voice channel is gone, or is a text one.
    #[error("no such voice channel")]
    NoChannel,
    /// No right to launch there, or function switched off (F541, F542).
    #[error(transparent)]
    Refused(#[from] LaunchRefusal),
}

impl RightsTable {
    /// May `user`, connected or not, launch in this voice channel (F541,
    /// F542)? Someone who left keeps their role, and an admin demoted while
    /// away has lost it.
    pub(crate) fn may_launch(&self, user: UserId, id: ChannelId) -> Result<(), LaunchLost> {
        let kind = voice_channel(self.layout(), id).map_err(|_| LaunchLost::NoChannel)?;
        let role = self.role_of(user).ok_or(LaunchRefusal::Forbidden)?;
        Ok(may_launch(role, self.playback(), kind.kind)?)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Bitrate, SharePolicy};

    use super::*;

    const ON: FeatureState = FeatureState::Enabled;
    const OFF: FeatureState = FeatureState::Disabled;
    const POLICIES: [PlaybackPolicy; 3] = [
        PlaybackPolicy::Everyone,
        PlaybackPolicy::Admins,
        PlaybackPolicy::Nobody,
    ];

    /// A voice channel with this right to launch, and `others` for the
    /// shares and the webcams.
    fn voice(playback: PlaybackPolicy, others: SharePolicy) -> ChannelKind {
        ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share: others,
            webcam: others,
            playback,
        }
    }

    fn launches(role: Role, state: FeatureState) -> [bool; 3] {
        POLICIES.map(|policy| may_launch(role, state, voice(policy, SharePolicy::Everyone)).is_ok())
    }

    /// F541: each value of the right, for each role; "nobody" is for the
    /// admins too.
    #[test]
    fn the_right_of_the_channel_names_who_launches() {
        assert_eq!(launches(Role::Member, ON), [true, false, false]);
        assert_eq!(launches(Role::Admin, ON), [true, true, false]);
        for role in [Role::Member, Role::Admin] {
            let text = may_launch(role, ON, ChannelKind::Text);
            assert_eq!(text, Err(LaunchRefusal::Forbidden));
        }
    }

    /// F541: apart from the rights to share and to send a webcam.
    #[test]
    fn the_rights_of_the_videos_change_nothing() {
        for others in [
            SharePolicy::Everyone,
            SharePolicy::Admins,
            SharePolicy::Nobody,
        ] {
            let member = |policy| may_launch(Role::Member, ON, voice(policy, others)).is_ok();
            assert_eq!(POLICIES.map(member), [true, false, false], "{others:?}");
        }
    }

    /// F542: switched off, nobody launches, whatever the channel; the refusal
    /// is not that of a missing right.
    #[test]
    fn nobody_launches_while_switched_off() {
        for role in [Role::Member, Role::Admin] {
            assert_eq!(launches(role, OFF), [false; 3]);
            let refused = may_launch(
                role,
                OFF,
                voice(PlaybackPolicy::Nobody, SharePolicy::Nobody),
            );
            assert_eq!(refused, Err(LaunchRefusal::Disabled));
        }
        let code = ErrorCode::from;
        assert_eq!(code(LaunchRefusal::Disabled), ErrorCode::InvalidState);
        assert_eq!(code(LaunchRefusal::Forbidden), ErrorCode::Forbidden);
    }

    /// F522: every case of the caller (requester or not, seated or not) and
    /// of the requester (seated or gone).
    #[test]
    fn an_entry_is_controlled_by_its_requester_an_admin_or_those_left() {
        let user = |id| UserId::new(id).unwrap();
        let (alice, bob) = (user(1), user(2));
        let control = |role, caller, seated: &[UserId]| {
            may_control(role, caller, alice, |user| seated.contains(&user))
        };
        for (caller, seated, member) in [
            // Alice asked for the entry.
            (alice, &[alice, bob][..], true),
            (alice, &[bob], false),
            (bob, &[alice, bob], false),
            (bob, &[bob], true),
            (bob, &[alice], false),
            (bob, &[], false),
        ] {
            assert_eq!(control(Role::Member, caller, seated), member, "{seated:?}");
            assert!(control(Role::Admin, caller, seated), "{seated:?}");
        }
    }

    /// F524, F543, F562: from inside the channel, a member sees the queue and
    /// clears what they asked for; an admin does it all, from outside too.
    #[test]
    fn the_queue_is_for_those_inside_and_the_admins() {
        for (role, seated, sees, clears, stops) in [
            (Role::Member, false, false, None, false),
            (Role::Member, true, true, Some(Clearing::Own), false),
            (Role::Admin, false, true, Some(Clearing::All), true),
            (Role::Admin, true, true, Some(Clearing::All), true),
        ] {
            assert_eq!(sees_queue(role, seated), sees, "{role:?} {seated}");
            assert_eq!(may_clear(role, seated), clears, "{role:?} {seated}");
            assert_eq!(may_stop(role), stops, "{role:?}");
            assert_eq!(may_reorder(role), stops, "{role:?}");
        }
    }

    /// F542, F546: the switch and the status are for the admins.
    #[test]
    fn only_admins_change_and_follow_the_settings() {
        assert_eq!(authorize_playback_settings(Role::Admin), Ok(()));
        assert!(sees_playback_status(Role::Admin));
        let denied = authorize_playback_settings(Role::Member).map_err(ErrorCode::from);
        assert_eq!(denied, Err(ErrorCode::Forbidden));
        assert!(!sees_playback_status(Role::Member));
    }
}
