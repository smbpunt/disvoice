//! Rights of the videos of a voice channel, shares and webcams: who sends one
//! (F119, F469, F474), who stops one (F124, F477), who learns who watches a
//! share (F460).

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelKind, ErrorCode, Role, SharePolicy, UserId, VideoKind,
};

use super::{Action, Denied, Ownership, RightsTable, Viewer, can_see_voice, voice_channel};

/// Right to send a video of this kind in a channel of this kind; a text
/// channel carries none.
pub(crate) fn video_policy(channel: ChannelKind, video: VideoKind) -> SharePolicy {
    match (channel, video) {
        (ChannelKind::Voice { share, .. }, VideoKind::Share) => share,
        (ChannelKind::Voice { webcam, .. }, VideoKind::Webcam) => webcam,
        (ChannelKind::Text, VideoKind::Share | VideoKind::Webcam) => SharePolicy::Nobody,
    }
}

/// Does `viewer` learn who watches a share of this channel, theirs or not?
/// The sharer and the admins, as long as they see the channel.
pub(crate) fn can_see_watchers(
    viewer: Viewer,
    share: Ownership,
    channel: ChannelId,
    audience: ChannelAudience,
) -> bool {
    let concerned = match share {
        Ownership::Own => true,
        Ownership::Others => viewer.role == Role::Admin,
    };
    concerned && can_see_voice(viewer, channel, audience)
}

impl RightsTable {
    /// May `user` send a video of this kind in this channel (F119, F469)? The
    /// channel first, as [`voice_channel`] says.
    pub(crate) fn may_send_video(
        &self,
        user: UserId,
        id: ChannelId,
        video: VideoKind,
    ) -> Result<(), ErrorCode> {
        let kind = voice_channel(self.layout(), id)?.kind;
        Ok(self.authorize(user, Action::SendVideo(video_policy(kind, video)))?)
    }

    /// May `caller` stop a video of `sender` (F124, F477)?
    pub(crate) fn may_stop_video(&self, caller: UserId, sender: UserId) -> Result<(), Denied> {
        self.authorize(caller, Action::StopVideo(Ownership::of(caller, sender)))
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Bitrate, ErrorCode};

    use super::*;
    use crate::rights::{HistoryFloor, authorize};

    fn authorize_video(role: Role, policy: SharePolicy) -> Result<(), Denied> {
        authorize(role, Action::SendVideo(policy))
    }

    const POLICIES: [SharePolicy; 3] = [
        SharePolicy::Everyone,
        SharePolicy::Admins,
        SharePolicy::Nobody,
    ];

    /// F474, right: that of the webcams is apart from that of the shares, and
    /// a text channel carries neither.
    #[test]
    fn each_kind_of_video_has_its_own_right() {
        for share in POLICIES {
            for webcam in POLICIES {
                let voice = ChannelKind::Voice {
                    playback: disvoice_protocol::PlaybackPolicy::default(),
                    bitrate: Bitrate::DEFAULT,
                    share,
                    webcam,
                };
                assert_eq!(video_policy(voice, VideoKind::Share), share);
                assert_eq!(video_policy(voice, VideoKind::Webcam), webcam);
                for video in [VideoKind::Share, VideoKind::Webcam] {
                    assert_eq!(video_policy(ChannelKind::Text, video), SharePolicy::Nobody);
                }
            }
        }
    }

    #[test]
    fn a_video_is_sent_by_those_its_right_names() {
        let allowed = |role| POLICIES.map(|policy| authorize_video(role, policy).is_ok());
        assert_eq!(allowed(Role::Member), [true, false, false]);
        assert_eq!(allowed(Role::Admin), [true, true, false]);
        let denied = authorize_video(Role::Member, SharePolicy::Admins).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }

    /// F460: the sharer and the admins, nobody else, and only in a channel
    /// they see.
    #[test]
    fn watchers_are_told_to_the_sharer_and_the_admins() {
        let channel = ChannelId::new(2).unwrap();
        let sees = |viewer, share, audience| can_see_watchers(viewer, share, channel, audience);
        let viewer = |role| Viewer::new(role, HistoryFloor::default());
        let (member, admin) = (viewer(Role::Member), viewer(Role::Admin));
        let (own, others) = (Ownership::Own, Ownership::Others);
        let guest = Viewer {
            guest: Some(channel),
            ..member
        };
        for (viewer, share, expected) in [
            (member, own, [true, false]),
            (member, others, [false, false]),
            (guest, own, [true, true]),
            (guest, others, [false, false]),
            (admin, own, [true, true]),
            (admin, others, [true, true]),
        ] {
            let seen = [ChannelAudience::Everyone, ChannelAudience::Admins]
                .map(|audience| sees(viewer, share, audience));
            assert_eq!(seen, expected, "{viewer:?} {share:?}");
        }
    }
}
