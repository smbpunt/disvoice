//! Rights of the videos of a voice channel, shares and webcams: who sends one
//! (F119, F469, F474), who stops one (F124, F477), who learns who watches a
//! share (F460).

use disvoice_protocol::{ChannelAudience, ChannelId, ChannelKind, Role, SharePolicy, VideoKind};

use super::{Action, Denied, Ownership, Viewer, authorize, can_see_voice};

/// Right to send a video of this kind in a channel of this kind; a text
/// channel carries none. `webcams`: that of the webcams, the same in all the
/// voice channels until each of them has its own (T172).
pub(crate) fn video_policy(
    channel: ChannelKind,
    video: VideoKind,
    webcams: SharePolicy,
) -> SharePolicy {
    match (channel, video) {
        (ChannelKind::Voice { share, .. }, VideoKind::Share) => share,
        (ChannelKind::Voice { .. }, VideoKind::Webcam) => webcams,
        (ChannelKind::Text, VideoKind::Share | VideoKind::Webcam) => SharePolicy::Nobody,
    }
}

/// Authorizes a user of this role to send a video where this is the right.
pub(crate) fn authorize_video(role: Role, policy: SharePolicy) -> Result<(), Denied> {
    authorize(role, Action::SendVideo(policy))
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

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Bitrate, ErrorCode};

    use super::*;
    use crate::rights::HistoryFloor;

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
            for webcams in POLICIES {
                let voice = ChannelKind::Voice {
                    bitrate: Bitrate::DEFAULT,
                    share,
                };
                let right = |channel, video| video_policy(channel, video, webcams);
                assert_eq!(right(voice, VideoKind::Share), share);
                assert_eq!(right(voice, VideoKind::Webcam), webcams);
                for video in [VideoKind::Share, VideoKind::Webcam] {
                    assert_eq!(right(ChannelKind::Text, video), SharePolicy::Nobody);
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
