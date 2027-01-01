//! Rights on the music and videos of a voice channel: who launches (F541),
//! who controls an entry (F522, F606), whose player passes a refused video (F536),
//! who changes and follows their settings
//! (F542, F546). The only place that decides: `playback` asks the first at
//! each launch and after each change of role, right or switch, the others at
//! each request.

use disvoice_protocol::{ChannelAction, ChannelId, ChannelType, ErrorCode, FeatureState, UserId};

use super::{
    Action, ChannelRules, Decision, Denied, Powers, RightsTable, WhyNot, authorize, decide,
};

/// Why a user cannot launch music or a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LaunchRefusal {
    /// Music and videos are switched off for the whole server (F542).
    #[error("music and videos are switched off")]
    Disabled,
    /// The list of the channel does not name this user (F541, F604).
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

/// May someone with these powers launch in this channel, while music and videos
/// are in `state` on the server? Switched off, nobody does, admins included
/// (F542); a text channel plays nothing.
pub(crate) fn may_launch(
    powers: Powers,
    state: FeatureState,
    channel: &ChannelRules,
) -> Result<(), LaunchRefusal> {
    let launching = match channel.channel_type {
        ChannelType::Voice => decide(powers, channel.policy.action(ChannelAction::Launch)),
        ChannelType::Text => Decision::Denied(WhyNot::Nobody),
    };
    match while_switched(state, launching) {
        Decision::Allowed(_) => Ok(()),
        Decision::Denied(WhyNot::SwitchedOff) => Err(LaunchRefusal::Disabled),
        Decision::Denied(_) => Err(LaunchRefusal::Forbidden),
    }
}

/// What becomes of `decision`, on what plays, while music and videos are in
/// `state`: nobody does it once they are switched off, admins included (F542).
pub(super) fn while_switched(state: FeatureState, decision: Decision) -> Decision {
    match state {
        FeatureState::Enabled => decision,
        FeatureState::Disabled => Decision::Denied(WhyNot::SwitchedOff),
    }
}

/// Do they moderate what the voice channels play, those they see (F600)?
fn moderates(powers: Powers) -> bool {
    decide(powers, Action::ModerateVoice).is_allowed()
}

/// Does someone with these powers learn whether a voice channel that they see
/// exists, by asking something about it from outside? The others are only told
/// whether they are in it.
pub(crate) fn learns_channels(powers: Powers) -> bool {
    moderates(powers)
}

/// Stops the music or the videos of a channel, from outside it too (F524).
pub(crate) fn may_stop(powers: Powers) -> bool {
    moderates(powers)
}

/// Entries that wait and that someone may remove at once (F524).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clearing {
    /// All of them.
    All,
    /// Those they asked for.
    Own,
}

/// What may someone with these powers, `seated` or not in the voice channel,
/// clear of its queue (F524)? `None`: nothing.
pub(crate) fn may_clear(powers: Powers, seated: bool) -> Option<Clearing> {
    if moderates(powers) {
        Some(Clearing::All)
    } else {
        seated.then_some(Clearing::Own)
    }
}

/// Does someone with these powers, `seated` or not in a voice channel that they
/// see, see its queues (F543)? What plays is seen by whoever sees the channel
/// (`can_see_voice`).
pub(crate) fn sees_queue(powers: Powers, seated: bool) -> bool {
    seated || moderates(powers)
}

/// Authorizes someone to switch music and videos on or off for the server, and
/// to read their status (F542, F546): admins only.
pub(crate) fn authorize_playback_settings(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageServer)
}

/// Does a session receive `playback_status` after each change (F546)? The
/// admins only.
pub(crate) fn sees_playback_status(powers: Powers) -> bool {
    authorize_playback_settings(powers).is_ok()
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
    /// F542)? Someone who left keeps their roles, and an admin demoted while
    /// away has lost theirs.
    pub(crate) fn may_launch(&self, user: UserId, id: ChannelId) -> Result<(), LaunchLost> {
        let channel = self.voice_channel(id);
        let channel = channel.map_err(|_| LaunchLost::NoChannel)?;
        let powers = self.powers_of(user).ok_or(LaunchRefusal::Forbidden)?;
        Ok(may_launch(powers, self.playback(), channel)?)
    }

    /// Does someone with these powers, `seated` or not in this voice channel, control what the
    /// others asked for there, and the order of its queue (F522, F562)? An
    /// admin always; whoever the list of the channel names, a guest included,
    /// only from inside (F606).
    pub(crate) fn controls_others(&self, powers: Powers, seated: bool, id: ChannelId) -> bool {
        let allowed = |action| decide(powers, action).is_allowed();
        let listed = |channel: &ChannelRules| {
            seated && allowed(channel.policy.action(ChannelAction::Control))
        };
        allowed(Action::ControlPlayback) || self.channel(id).is_some_and(listed)
    }

    /// May `caller`, who has these powers, control an entry of this channel asked for by `requester`
    /// (pause, position, skip, removal, speed)? Whoever controls those of the
    /// others ([`Self::controls_others`]); the others only from inside: what
    /// they asked for themselves, or what someone who left the channel asked
    /// for. The requester who comes back takes it over again. `seated` tells who
    /// is in the voice channel of the entry now.
    pub(crate) fn may_control(
        &self,
        id: ChannelId,
        powers: Powers,
        (caller, requester): (UserId, UserId),
        seated: impl Fn(UserId) -> bool,
    ) -> bool {
        self.controls_others(powers, seated(caller), id)
            || (seated(caller) && (caller == requester || !seated(requester)))
    }

    /// Does the player of `caller`, who has these powers and watches a video of this channel asked
    /// for by `requester`, decide alone that it does not play (F536)? The others
    /// need everyone who watches it.
    pub(crate) fn passes_alone(
        &self,
        id: ChannelId,
        powers: Powers,
        (caller, requester): (UserId, UserId),
    ) -> bool {
        caller == requester || self.controls_others(powers, true, id)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ServerRight;

    use super::*;
    use crate::channel_settings::OwnSettings;
    use crate::channel_settings::fixtures::{channel, lists, open_layout};
    use crate::rights::channel_fixtures::rules_with;
    use crate::rights::fixtures::{EVERYONE, MEMBER, Rank, powers};
    use crate::rights::table_of;

    const ON: FeatureState = FeatureState::Enabled;
    const OFF: FeatureState = FeatureState::Disabled;
    const LAUNCH: ChannelAction = ChannelAction::Launch;
    const CONTROL: ChannelAction = ChannelAction::Control;

    fn voice(own: OwnSettings) -> ChannelRules {
        rules_with(ChannelType::Voice, own)
    }

    /// Who launches where everyone may, where the members may and where only the
    /// admins may.
    fn launches(powers: Powers, state: FeatureState) -> [bool; 3] {
        let choices: [&[u64]; 3] = [&[EVERYONE], &[MEMBER], &[]];
        choices.map(|roles| may_launch(powers, state, &voice(lists(&[(LAUNCH, roles)]))).is_ok())
    }

    /// F541, F604: each list, for each role.
    #[test]
    fn the_list_of_the_channel_names_who_launches() {
        assert_eq!(launches(powers(Rank::Visitor), ON), [true, false, false]);
        assert_eq!(launches(Powers::member(), ON), [true, true, false]);
        assert_eq!(launches(Powers::admin(), ON), [true, true, true]);
        let text = rules_with(ChannelType::Text, OwnSettings::default());
        for role in [Powers::member(), Powers::admin()] {
            let refused = may_launch(role, ON, &text);
            assert_eq!(refused, Err(LaunchRefusal::Forbidden));
        }
    }

    /// F541: apart from the lists of the shares and of the webcams.
    #[test]
    fn the_lists_of_the_videos_change_nothing() {
        let (share, webcam) = (ChannelAction::Share, ChannelAction::Webcam);
        for others in [&[EVERYONE][..], &[]] {
            for (launch, allowed) in [(&[MEMBER][..], true), (&[], false)] {
                let own = lists(&[(LAUNCH, launch), (share, others), (webcam, others)]);
                let launched = may_launch(Powers::member(), ON, &voice(own));
                assert_eq!(launched.is_ok(), allowed, "{others:?}");
            }
        }
    }

    /// F542: switched off, nobody launches, whatever the channel; the refusal
    /// is not that of a missing right.
    #[test]
    fn nobody_launches_while_switched_off() {
        for role in [Powers::member(), Powers::admin()] {
            assert_eq!(launches(role, OFF), [false; 3]);
            let refused = may_launch(role, OFF, &voice(lists(&[(LAUNCH, &[])])));
            assert_eq!(refused, Err(LaunchRefusal::Disabled));
        }
        let code = ErrorCode::from;
        assert_eq!(code(LaunchRefusal::Disabled), ErrorCode::InvalidState);
        assert_eq!(code(LaunchRefusal::Forbidden), ErrorCode::Forbidden);
    }

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// Alice (1) and Bob (2), members, and an admin (3), with a voice channel (1)
    /// whose list of control is this one.
    fn controlled_by(roles: &[u64]) -> std::sync::Arc<RightsTable> {
        let ranks = [(1, Rank::Member), (2, Rank::Member), (3, Rank::Admin)];
        let own = lists(&[(CONTROL, roles)]);
        let channels = vec![channel(1, ChannelType::Voice, own)];
        table_of(1, &ranks, open_layout(channels))
    }

    /// F522, F606, #22: every case of the caller (requester or not, seated or
    /// not) and of the requester (seated or gone), where only the admins control
    /// and where the members do.
    #[test]
    fn an_entry_is_controlled_by_its_requester_the_list_or_those_left() {
        let (alice, bob, admin) = (user(1), user(2), user(3));
        let channel = ChannelId::new(1).unwrap();
        let (admins, members) = (controlled_by(&[]), controlled_by(&[MEMBER]));
        for (caller, seated, by_admins, by_members) in [
            // Alice asked for the entry.
            (alice, &[alice, bob][..], true, true),
            (alice, &[bob], false, false),
            (bob, &[alice, bob], false, true),
            (bob, &[bob], true, true),
            (bob, &[alice], false, false),
            (bob, &[], false, false),
            (admin, &[alice, bob], true, true),
            (admin, &[], true, true),
        ] {
            for (table, expected) in [(&admins, by_admins), (&members, by_members)] {
                let powers = table.powers_of(caller).unwrap();
                let inside = |user| seated.contains(&user);
                let controls = table.may_control(channel, powers, (caller, alice), inside);
                assert_eq!(controls, expected, "{caller:?} {seated:?}");
            }
        }
        // The order of the queue, and a refused video passed alone.
        let (member, chief) = (Powers::member(), Powers::admin());
        assert!(members.controls_others(member, true, channel));
        assert!(!members.controls_others(member, false, channel));
        assert!(!admins.controls_others(member, true, channel));
        assert!(admins.controls_others(chief, false, channel));
        assert!(members.passes_alone(channel, member, (bob, alice)));
        assert!(!admins.passes_alone(channel, member, (bob, alice)));
        assert!(admins.passes_alone(channel, member, (alice, alice)));
    }

    /// F524, F543, F600: from inside the channel, a member sees the queue and
    /// clears what they asked for; whoever moderates the voice sees, clears and
    /// stops it all, from outside too.
    #[test]
    fn the_queue_is_for_those_inside_and_the_moderators() {
        let moderator = Powers::with(ServerRight::ModerateVoice);
        for (role, seated, sees, clears, stops) in [
            (Powers::member(), false, false, None, false),
            (Powers::member(), true, true, Some(Clearing::Own), false),
            (moderator, false, true, Some(Clearing::All), true),
            (moderator, true, true, Some(Clearing::All), true),
            (Powers::admin(), false, true, Some(Clearing::All), true),
            (Powers::admin(), true, true, Some(Clearing::All), true),
        ] {
            assert_eq!(sees_queue(role, seated), sees, "{role:?} {seated}");
            assert_eq!(may_clear(role, seated), clears, "{role:?} {seated}");
            assert_eq!(may_stop(role), stops, "{role:?}");
        }
    }

    /// F542, F546: the switch and the status are for the admins.
    #[test]
    fn only_admins_change_and_follow_the_settings() {
        assert_eq!(authorize_playback_settings(Powers::admin()), Ok(()));
        assert!(sees_playback_status(Powers::admin()));
        let denied = authorize_playback_settings(Powers::member()).map_err(ErrorCode::from);
        assert_eq!(denied, Err(ErrorCode::Forbidden));
        assert!(!sees_playback_status(Powers::member()));
    }
}
