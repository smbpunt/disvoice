//! Rights of the videos of a voice channel, shares and webcams: who sends one
//! (F119, F469, F474), who stops one (F124, F477), who learns who watches a
//! share (F460).

use disvoice_protocol::{ChannelAction, ChannelId, ErrorCode, VideoKind};

use super::{
    Action, ChannelPolicy, Denied, Gesture, Occupant, Ownership, RightsTable, Seated, Viewer,
    can_see_channel, can_see_voice, decide,
};

/// Sending a video of this kind, each with its own list.
fn sending(video: VideoKind) -> ChannelAction {
    match video {
        VideoKind::Share => ChannelAction::Share,
        VideoKind::Webcam => ChannelAction::Webcam,
    }
}

/// Does `viewer` learn who watches a share of this channel, theirs or not?
/// The sharer, and those who moderate the voice of this channel: they see it, and
/// being its guest is not seeing it (F600, X222).
pub(crate) fn can_see_watchers(
    viewer: Viewer,
    share: Ownership,
    channel: ChannelId,
    policy: &ChannelPolicy,
) -> bool {
    match share {
        Ownership::Own => can_see_voice(viewer, channel, policy),
        Ownership::Others => {
            decide(viewer.powers, Action::ModerateVoice).is_allowed()
                && can_see_channel(viewer.powers, policy)
        }
    }
}

impl RightsTable {
    /// May this occupant send a video of this kind in this channel (F119, F469,
    /// F605)? The channel first, as [`RightsTable::voice_channel`] says.
    pub(crate) fn may_send_video(
        &self,
        occupant: Occupant,
        id: ChannelId,
        video: VideoKind,
    ) -> Result<(), ErrorCode> {
        self.authorize_inside(occupant, id, sending(video))
    }

    /// May `by` stop a video of `sender`, theirs or in a channel they see (F124,
    /// F477, F600)?
    pub(crate) fn may_stop_video(&self, by: Seated, sender: Seated) -> Result<(), Denied> {
        self.act_in_voice(by, sender, Gesture::StopVideo)
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{HistoryMode, ServerRight};

    use super::*;
    use crate::channel_settings::fixtures::lists;
    use crate::rights::channel_fixtures::{open_policy, policy_with, reserved_policy};
    use crate::rights::fixtures::{EVERYONE, MEMBER};
    use crate::rights::{Powers, authorize};

    /// F474, F604: each kind of video follows its own list, apart from the other.
    #[test]
    fn a_video_is_sent_by_those_its_own_list_names() {
        let choices: [&[u64]; 3] = [&[EVERYONE], &[MEMBER], &[]];
        for (shares, members_share) in choices.into_iter().zip([true, true, false]) {
            for (webcams, members_show) in choices.into_iter().zip([true, true, false]) {
                let policy = policy_with(lists(&[
                    (ChannelAction::Share, shares),
                    (ChannelAction::Webcam, webcams),
                ]));
                let sends = |powers, video| authorize(powers, policy.action(sending(video)));
                let member = [VideoKind::Share, VideoKind::Webcam]
                    .map(|video| sends(Powers::member(), video).is_ok());
                assert_eq!(member, [members_share, members_show]);
                let admin = [VideoKind::Share, VideoKind::Webcam]
                    .map(|video| sends(Powers::admin(), video).is_ok());
                assert_eq!(admin, [true, true]);
            }
        }
        let reserved = policy_with(lists(&[(ChannelAction::Share, &[])]));
        let denied = authorize(Powers::member(), reserved.action(ChannelAction::Share));
        assert_eq!(ErrorCode::from(denied.unwrap_err()), ErrorCode::Forbidden);
    }

    /// F460, F600: the sharer and those who moderate the voice, nobody else, and
    /// only in a channel they see.
    #[test]
    fn watchers_are_told_to_the_sharer_and_the_moderators() {
        let channel = ChannelId::new(2).unwrap();
        let sees = |viewer, share, policy: &ChannelPolicy| {
            can_see_watchers(viewer, share, channel, policy)
        };
        let viewer = |powers| Viewer::new(powers);
        let (member, admin) = (viewer(Powers::member()), viewer(Powers::admin()));
        let moderator = viewer(Powers::with(ServerRight::ModerateVoice));
        let (own, others) = (Ownership::Own, Ownership::Others);
        let guest = Viewer {
            guest: Some(channel),
            ..member
        };
        let invited_moderator = Viewer {
            guest: Some(channel),
            ..moderator
        };
        for (viewer, share, expected) in [
            (member, own, [true, false]),
            (member, others, [false, false]),
            (guest, own, [true, true]),
            (guest, others, [false, false]),
            (invited_moderator, own, [true, true]),
            (invited_moderator, others, [true, false]),
            (moderator, others, [true, false]),
            (admin, own, [true, true]),
            (admin, others, [true, true]),
        ] {
            let history = HistoryMode::Full;
            let seen = [open_policy(history), reserved_policy(history)]
                .map(|policy| sees(viewer, share, &policy));
            assert_eq!(seen, expected, "{viewer:?} {share:?}");
        }
    }
}
