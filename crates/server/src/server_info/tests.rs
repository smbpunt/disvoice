//! The state told to a viewer.

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, reserved};
use crate::rights::Powers;
use crate::rights::channel_fixtures::open_channels;
use crate::rights::fixtures::{Rank, roles_of};
use disvoice_protocol::{ChannelType, ServerMute, ShareAudio, ShareSource, UserId, VideoBitrate};

fn view() -> ServerView {
    let channels = [ChannelId::new(1).unwrap(), ChannelId::new(2).unwrap()];
    ServerView {
        settings: ServerSettings {
            name: ServerName::new("s").unwrap(),
            password: None,
            max_users: MaxUsers::DEFAULT,
            video: VideoLimits {
                share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
                ..VideoLimits::default()
            },
            priority_attenuation: PriorityAttenuation::from_percent(40).unwrap(),
            limits: crate::files::default_limits(),
            gif_library: GifLibraryState::Enabled,
            profile_features: ProfileFeatures::default(),
            direct: DirectFeatures::default(),
            direct_keep: Retention::Forever,
            server_photo: FeatureState::Enabled,
            link_previews: FeatureState::Enabled,
            playback: PlaybackSettings::default(),
        },
        program: Presence::Absent,
        channels: Arc::new(open_channels(vec![
            channel(1, ChannelType::Voice, OwnSettings::default()),
            channel(2, ChannelType::Voice, reserved()),
        ])),
        roles: roles_of(&[(1, Rank::Member)])
            .view_for(UserId::new(1).unwrap())
            .unwrap(),
        photo: None,
        theme: None,
        users: Vec::new(),
        voice_states: channels
            .map(|channel_id| VoiceState {
                user_id: UserId::new(1).unwrap(),
                channel_id,
                server_mute: ServerMute::Unmuted,
                self_voice: disvoice_protocol::SelfVoice::Open,
                speech: disvoice_protocol::SpeechRight::Allowed,
            })
            .to_vec(),
        shares: channels
            .map(|channel_id| ShareInfo {
                user_id: UserId::new(1).unwrap(),
                channel_id,
                source: ShareSource::Window,
                audio: ShareAudio::Silent,
            })
            .to_vec(),
        webcams: channels
            .map(|channel_id| WebcamInfo {
                user_id: UserId::new(1).unwrap(),
                channel_id,
            })
            .to_vec(),
        seat: None,
        playbacks: Vec::new(),
        unread: channels
            .map(|channel_id| UnreadCount {
                channel_id,
                count: 1,
                mentions: 0,
                everyone_mentions: 0,
                replies: 0,
            })
            .to_vec(),
        conversation_unread: Vec::new(),
        direct_peers: DirectPeers::default(),
        alert: StorageAlert::None,
        member_count: MemberCount::new(1).unwrap(),
    }
}

fn viewer(powers: Powers) -> Viewer {
    Viewer::new(powers)
}

#[test]
fn hidden_channels_vanish_with_their_presences_shares_and_unread() {
    let public = ChannelId::new(1).unwrap();
    let member = snapshot(viewer(Powers::member()), view());
    assert_eq!(member.channels.len(), 1);
    assert_eq!(member.voice_states.len(), 1);
    assert_eq!(member.shares.len(), 1);
    assert_eq!(member.webcams.len(), 1);
    assert_eq!(member.webcams[0].channel_id, public);
    assert_eq!(
        member.unread[..],
        [UnreadCount {
            channel_id: public,
            count: 1,
            mentions: 0,
            everyone_mentions: 0,
            replies: 0,
        }]
    );
    let admin = snapshot(viewer(Powers::admin()), view());
    assert_eq!(admin.channels.len(), 2);
    assert_eq!(admin.voice_states.len(), 2);
    assert_eq!(admin.shares.len(), 2);
    assert_eq!(admin.unread.len(), 2);
    assert_eq!(admin.video_limits.share_bitrate.kbps(), 6000);
    let others = VideoLimits {
        share_bitrate: VideoBitrate::DEFAULT,
        ..admin.video_limits
    };
    assert_eq!(others, VideoLimits::default());
    assert_eq!(admin.webcams.len(), 2);
    assert_eq!(admin.priority_attenuation_percent.percent(), 40);
}

/// F110: the guest sees the reserved channel, its presences and its shares,
/// not its unread counts.
#[test]
fn guest_sees_the_voice_of_its_channel_without_its_unread() {
    let guest = Viewer {
        guest: ChannelId::new(2).ok(),
        ..viewer(Powers::member())
    };
    let seen = snapshot(guest, view());
    assert_eq!(seen.channels.len(), 2);
    assert_eq!(seen.voice_states.len(), 2);
    assert_eq!(seen.shares.len(), 2);
    assert_eq!(seen.webcams.len(), 2);
    assert_eq!(seen.unread.len(), 1);
}

/// F542: the switch of the server is what the clients read; music needs
/// its program too, whatever the switch (F546).
#[test]
fn the_features_follow_the_switch_of_the_playback() {
    use FeatureState::{Disabled, Enabled};
    for (state, program, music) in [
        (Enabled, Presence::Absent, Disabled),
        (Disabled, Presence::Absent, Disabled),
        (Enabled, Presence::Connected, Enabled),
        (Disabled, Presence::Connected, Disabled),
    ] {
        let mut view = view();
        view.settings.playback.state = state;
        view.program = program;
        let seen = snapshot(viewer(Powers::member()), view);
        assert_eq!(seen.features.playback, state);
        assert_eq!(seen.features.music, music, "{state:?} {program:?}");
    }
}
