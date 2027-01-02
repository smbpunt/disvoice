//! Link previews, priority speech, videos, theme, music and videos played.

use disvoice_protocol::{ClientMessage as M, *};

use super::Examples;
use super::shared::*;

pub fn examples() -> Examples<M> {
    let mut all = previews_and_priority();
    all.extend(videos());
    all.extend(theme());
    all.extend(playback());
    all.extend(playback_control());
    all
}

fn previews_and_priority() -> Examples<M> {
    let set = |edit| ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(edit));
    let domains = |domain: &str| list(vec![PreviewDomain::new(domain).unwrap()]);
    let priority = |state| ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state });
    vec![
        (
            "",
            ClientMessage::LinkPreview(LinkPreviewRequest::RemoveLinkPreview {
                message_id: id(90),
            }),
        ),
        (
            "",
            ClientMessage::LinkPreview(LinkPreviewRequest::GetLinkPreviewSettings),
        ),
        (
            "every setting",
            set(LinkPreviewSettingsEdit {
                state: Edit::To(FeatureState::Disabled),
                allowed_domains: Edit::To(domains("permis.example")),
                blocked_domains: Edit::To(domains("refuse.example")),
            }),
        ),
        (
            "one list emptied",
            set(LinkPreviewSettingsEdit {
                state: Edit::Unchanged,
                allowed_domains: Edit::To(list(Vec::new())),
                blocked_domains: Edit::Unchanged,
            }),
        ),
        (
            "nothing",
            set(LinkPreviewSettingsEdit {
                state: Edit::Unchanged,
                allowed_domains: Edit::Unchanged,
                blocked_domains: Edit::Unchanged,
            }),
        ),
        ("priority", priority(PriorityState::Priority)),
        ("normal", priority(PriorityState::Normal)),
        (
            "",
            ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation {
                percent: PriorityAttenuation::from_percent(50).unwrap(),
            }),
        ),
    ]
}

fn videos() -> Examples<M> {
    let limits = |limits| ClientMessage::Video(VideoRequest::SetVideoLimits { limits });
    let share = |definition| Edit::To(ShareDefinition::new(definition).unwrap());
    let webcam = |definition| Edit::To(WebcamDefinition::new(definition).unwrap());
    let view = |(slot, kind, version, audio)| VideoView {
        slot: int(slot),
        mark: ViewMark(3),
        user_id: id(7),
        kind,
        version,
        audio,
    };
    let views = [
        (0, VideoKind::Share, ViewVersion::Full, ViewAudio::On),
        (1, VideoKind::Webcam, ViewVersion::Light, ViewAudio::Off),
        (2, VideoKind::Webcam, ViewVersion::Paused, ViewAudio::Off),
    ];
    let every = VideoLimitsEdit {
        share_definition: share(VideoDefinition::P720),
        share_frame_rate: Edit::To(FrameRate::Fps30),
        share_bitrate: Edit::To(VideoBitrate::from_kbps(4_000).unwrap()),
        webcam_definition: webcam(VideoDefinition::P480),
        webcam_bitrate: Edit::To(int(900)),
        webcams_per_channel: Edit::To(int(4)),
    };
    let some = VideoLimitsEdit {
        share_definition: share(VideoDefinition::P1440),
        share_frame_rate: Edit::To(FrameRate::Fps60),
        webcam_definition: webcam(VideoDefinition::P1080),
        ..VideoLimitsEdit::default()
    };
    vec![
        (
            "",
            ClientMessage::Video(VideoRequest::UpdateShare {
                source: ShareSource::Window,
                audio: ShareAudio::WithAudio,
            }),
        ),
        ("", ClientMessage::Video(VideoRequest::StartWebcam)),
        (
            "",
            ClientMessage::Video(VideoRequest::StopWebcam { user_id: id(7) }),
        ),
        (
            "",
            ClientMessage::Video(VideoRequest::SetVideoViews {
                views: list(views.into_iter().map(view).collect()),
            }),
        ),
        ("every setting", limits(every)),
        ("some settings", limits(some)),
        (
            "one setting",
            limits(VideoLimitsEdit {
                webcams_per_channel: Edit::To(int(2)),
                ..VideoLimitsEdit::default()
            }),
        ),
        ("nothing", limits(VideoLimitsEdit::default())),
    ]
}

fn theme() -> Examples<M> {
    let set = |background| {
        ClientMessage::Theme(ThemeRequest::SetServerTheme {
            values: ThemeValues::new("name = \"Nuit\"\n").unwrap(),
            background,
        })
    };
    vec![
        ("without background", set(None)),
        ("with a background", set(Some(id(31)))),
        ("", ClientMessage::Theme(ThemeRequest::RemoveServerTheme)),
        ("", ClientMessage::Theme(ThemeRequest::FetchServerTheme)),
    ]
}

fn playback() -> Examples<M> {
    let start = |media, target| {
        ClientMessage::Playback(PlaybackRequest::StartPlayback {
            text_channel_id: id(4),
            media,
            target,
        })
    };
    let enabled = |state| ClientMessage::Playback(PlaybackRequest::SetPlaybackEnabled { state });
    let (channel_id, media) = (id(5), PlaybackMedia::Video);
    vec![
        (
            "a piece of music",
            start(
                PlaybackMedia::Music,
                PlaybackTarget::Video {
                    video_id: text("abcdefghijk"),
                },
            ),
        ),
        (
            "a playlist",
            start(
                PlaybackMedia::Music,
                PlaybackTarget::Playlist {
                    playlist_id: text("PL0123456789"),
                },
            ),
        ),
        (
            "the link of a message",
            start(media, PlaybackTarget::Message { message_id: id(90) }),
        ),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::SearchPlayback {
                text: text("valse"),
            }),
        ),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::ClearPlaybackQueue { channel_id, media }),
        ),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::StopPlayback { channel_id, media }),
        ),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::FetchPlayback { channel_id }),
        ),
        ("enabled", enabled(FeatureState::Enabled)),
        ("disabled", enabled(FeatureState::Disabled)),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::GetPlaybackStatus),
        ),
    ]
}

fn playback_control() -> Examples<M> {
    let entry_id = id(70);
    let control =
        |action| ClientMessage::Playback(PlaybackRequest::ControlPlayback { entry_id, action });
    let speed = |speed| control(PlaybackAction::SetSpeed { speed });
    let moved =
        |before| ClientMessage::Playback(PlaybackRequest::MovePlaybackEntry { entry_id, before });
    let report =
        |report| ClientMessage::Playback(PlaybackRequest::ReportPlayback { entry_id, report });
    let position_ms = int(61_500);
    vec![
        ("pause", control(PlaybackAction::Pause { position_ms })),
        ("resume", control(PlaybackAction::Resume { position_ms })),
        ("seek", control(PlaybackAction::Seek { position_ms })),
        ("skip", control(PlaybackAction::Skip)),
        ("remove", control(PlaybackAction::Remove)),
        ("normal speed", speed(PlaybackSpeed::Normal)),
        ("faster", speed(PlaybackSpeed::Faster)),
        ("fast", speed(PlaybackSpeed::Fast)),
        ("double speed", speed(PlaybackSpeed::Double)),
        ("to the end", moved(None)),
        ("before another", moved(Some(id(71)))),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::WatchPlayback { entry_id }),
        ),
        (
            "",
            ClientMessage::Playback(PlaybackRequest::UnwatchPlayback { entry_id }),
        ),
        (
            "playing",
            report(PlaybackReport::Playing {
                duration_ms: int(212_000),
                position_ms,
            }),
        ),
        ("blocked", report(PlaybackReport::Blocked)),
        ("live", report(PlaybackReport::Live)),
    ]
}
