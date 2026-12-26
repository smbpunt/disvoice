//! Videos that the right of their channel no longer allows their sender
//! (F119, F469): after a change of right, of role, or a video announced
//! during that change.

use disvoice_protocol::{ChannelId, ErrorCode, Role, ShareStopReason};

use crate::hub::OnlineSession;
use crate::net::{Context, internal};
use crate::rights::{authorize_video, video_policy};
use crate::server_info::Layout;
use crate::voice::requests::read_layout;
use crate::voice::{VideoId, VideoOrder};

/// Stops the shares and the webcams that are no longer allowed.
///
/// The videos are listed before the rights are read: one accepted meanwhile
/// under a newer right is not judged on the former one. It has its own check,
/// after its announcement (`voice::video_requests`).
pub(crate) async fn stop_unallowed_videos(context: &Context) -> Result<(), ErrorCode> {
    let voice = context.voice.snapshot().await.map_err(internal)?;
    let layout = read_layout(context).await?;
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let unallowed = unallowed_videos(voice.videos(), &layout, &sessions);
    if unallowed.is_empty() {
        return Ok(());
    }
    let order = VideoOrder::Stop(unallowed, ShareStopReason::NotAllowed);
    context.voice.video(order).await
}

/// Videos that the right of their channel no longer authorizes. A sender
/// unknown to the registry is treated as a member; a vanished channel is left
/// to the voice exit (`left_voice`).
fn unallowed_videos(
    videos: impl Iterator<Item = (VideoId, ChannelId)>,
    layout: &Layout,
    sessions: &[OnlineSession],
) -> Vec<VideoId> {
    let unallowed = |(video, channel): &(VideoId, ChannelId)| {
        let Some(channel) = layout.channels.iter().find(|known| known.id == *channel) else {
            return false;
        };
        let role = sessions
            .iter()
            .find(|session| session.user.user_id == video.user)
            .map_or(Role::Member, |session| session.user.role);
        authorize_video(role, video_policy(channel.kind, video.kind)).is_err()
    };
    videos.filter(unallowed).map(|(video, _)| video).collect()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelAudience, ChannelInfo, ChannelKind, SharePolicy, UserId};

    use super::super::tests::{channel, layout, session};
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// Channels 1 to 3, whose shares go to the admins, to nobody and to
    /// everyone; `webcam`: right to send a webcam in the three of them.
    fn channels(webcam: SharePolicy) -> Layout {
        let voice = |id, share| ChannelInfo {
            kind: ChannelKind::Voice {
                playback: disvoice_protocol::PlaybackPolicy::default(),
                bitrate: disvoice_protocol::Bitrate::DEFAULT,
                share,
                webcam,
            },
            ..channel(id, ChannelAudience::Everyone)
        };
        layout(vec![
            voice(1, SharePolicy::Admins),
            voice(2, SharePolicy::Nobody),
            voice(3, SharePolicy::Everyone),
        ])
    }

    /// F119, F469: a change of right stops the videos that are no longer
    /// allowed to their sender, shares and webcams apart. User 1 is a member,
    /// user 2 an admin, user 3 is no longer connected.
    #[test]
    fn videos_no_longer_allowed_are_listed() {
        let sessions = [session(1, Role::Member), session(2, Role::Admin)];
        let unallowed = |video: fn(UserId) -> VideoId, webcam| {
            let videos = [(1, 1), (2, 1), (2, 2), (3, 1), (1, 3), (1, 9)]
                .map(|(id, room)| (video(user(id)), ChannelId::new(room).unwrap()));
            let listed = unallowed_videos(videos.into_iter(), &channels(webcam), &sessions);
            assert!(listed.iter().all(|listed| *listed == video(listed.user)));
            listed
                .iter()
                .map(|video| video.user.get())
                .collect::<Vec<u64>>()
        };
        assert_eq!(unallowed(VideoId::share, SharePolicy::Everyone), [1, 2, 3]);
        assert!(unallowed(VideoId::webcam, SharePolicy::Everyone).is_empty());
        assert_eq!(unallowed(VideoId::webcam, SharePolicy::Admins), [1, 3, 1]);
        let nobody = [1, 2, 2, 3, 1];
        assert_eq!(unallowed(VideoId::webcam, SharePolicy::Nobody), nobody);
    }
}
