//! Link previews, priority speech, videos, theme, music and videos played.

use disvoice_protocol::companion::CompanionFault;
use disvoice_protocol::{ServerMessage as M, *};

use super::Examples;
use super::chat::previews;
use super::shared::*;
use super::state::{current, queued, share, video_limits};

pub fn examples() -> Examples<M> {
    let mut all = previews_and_priority();
    all.extend(videos());
    all.extend(theme());
    all.extend(playback());
    all.extend(queue());
    all.extend(companion());
    all
}

fn previews_and_priority() -> Examples<M> {
    let (channel_id, message_id) = (id(4), id(90));
    let added = |(label, preview)| {
        let added = LinkPreviewEvent::LinkPreviewAdded {
            channel_id,
            message_id,
            preview,
        };
        (label, ServerMessage::LinkPreview(added))
    };
    let mut all: Examples<M> = previews().into_iter().map(added).collect();
    let domains = |domain: &str| list(vec![PreviewDomain::new(domain).unwrap()]);
    let speaker = |state| {
        ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
            user_id: id(7),
            channel_id: id(5),
            state,
        })
    };
    all.extend([
        (
            "",
            ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved {
                channel_id,
                message_id,
            }),
        ),
        (
            "",
            ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewModerated {
                channel_id,
                message_id,
            }),
        ),
        (
            "",
            ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(
                LinkPreviewSettings {
                    state: FeatureState::Enabled,
                    allowed_domains: domains("permis.example"),
                    blocked_domains: domains("refuse.example"),
                },
            )),
        ),
        ("priority", speaker(PriorityState::Priority)),
        ("normal", speaker(PriorityState::Normal)),
        (
            "",
            ServerMessage::Priority(PriorityEvent::PriorityAttenuationChanged {
                percent: PriorityAttenuation::from_percent(50).unwrap(),
            }),
        ),
    ]);
    all
}

fn videos() -> Examples<M> {
    let (user_id, channel_id) = (id(7), id(5));
    let wanted = |kind, versions: &[VideoVersion]| {
        ServerMessage::Video(VideoEvent::VideoVersionsWanted {
            kind,
            versions: list(versions.to_vec()),
        })
    };
    let view = |(slot, version)| ServedView {
        slot: int(slot),
        mark: ViewMark(3),
        version,
    };
    let views = [
        (0, ViewVersion::Full),
        (1, ViewVersion::Light),
        (2, ViewVersion::Paused),
    ];
    let lower = VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
        share_frame_rate: FrameRate::Fps30,
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        ..video_limits()
    };
    let window = ShareInfo {
        source: ShareSource::Window,
        audio: ShareAudio::Silent,
        ..share()
    };
    vec![
        (
            "",
            ServerMessage::Video(VideoEvent::ShareUpdated { share: window }),
        ),
        (
            "",
            ServerMessage::Video(VideoEvent::WebcamStarted {
                user_id,
                channel_id,
            }),
        ),
        (
            "",
            ServerMessage::Video(VideoEvent::WebcamStopped {
                user_id,
                channel_id,
                reason: ShareStopReason::LeftVoice,
            }),
        ),
        (
            "both",
            wanted(VideoKind::Share, &[VideoVersion::Full, VideoVersion::Light]),
        ),
        ("none", wanted(VideoKind::Webcam, &[])),
        (
            "",
            ServerMessage::Video(VideoEvent::VideoViewsServed {
                views: list(views.into_iter().map(view).collect()),
            }),
        ),
        (
            "",
            ServerMessage::Video(VideoEvent::ShareWatchers {
                user_id,
                watchers: ids(&[8, 9]),
            }),
        ),
        (
            "",
            ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits: lower }),
        ),
    ]
}

fn theme() -> Examples<M> {
    let theme_id = ThemeId::from_bytes([0x17; 16]);
    let answer = |theme| {
        ServerMessage::Theme(ThemeEvent::ServerTheme {
            request_id: REQUEST,
            theme,
        })
    };
    let theme = |background| {
        Some(ServerTheme {
            id: theme_id,
            values: ThemeValues::new("name = \"Nuit\"\n").unwrap(),
            background,
        })
    };
    let background = |format| {
        Some(ThemeBackground {
            size: int(123_456),
            format,
            dimensions: BackgroundDimensions::new(1_920, 1_080).unwrap(),
        })
    };
    let changed = |theme| ServerMessage::Theme(ThemeEvent::ServerThemeChanged { theme });
    vec![
        ("none", answer(None)),
        ("without background", answer(theme(None))),
        ("png", answer(theme(background(BackgroundFormat::Png)))),
        ("jpeg", answer(theme(background(BackgroundFormat::Jpeg)))),
        ("chosen", changed(Some(theme_id))),
        ("removed", changed(None)),
    ]
}

fn playback() -> Examples<M> {
    let changed = |media, current| {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id: id(5),
            media,
            current,
        })
    };
    let (music, video) = (PlaybackMedia::Music, PlaybackMedia::Video);
    let held = |hold| changed(music, Some(current(Some(hold), PlaybackState::Waiting)));
    let at = |speed| {
        let mut playing = current(None, PlaybackState::Playing);
        playing.clock.speed = speed;
        playing.entry = queued(71);
        changed(video, Some(playing))
    };
    let failed = |reason| {
        ServerMessage::Playback(PlaybackEvent::PlaybackFailed {
            request_id: REQUEST,
            reason,
        })
    };
    let retry_in_ms = int(900_000);
    vec![
        ("nothing", changed(video, None)),
        (
            "loading",
            changed(music, Some(current(None, PlaybackState::Loading))),
        ),
        (
            "paused",
            changed(video, Some(current(None, PlaybackState::Paused))),
        ),
        ("playing", at(PlaybackSpeed::Normal)),
        ("faster", at(PlaybackSpeed::Faster)),
        ("fast", at(PlaybackSpeed::Fast)),
        ("double speed", at(PlaybackSpeed::Double)),
        ("refused", held(PlaybackHold::Refused { retry_in_ms })),
        ("lost", held(PlaybackHold::Lost)),
        ("ready", held(PlaybackHold::Ready)),
        (
            "music not installed",
            failed(PlaybackFailure::MusicNotInstalled),
        ),
        (
            "music unavailable",
            failed(PlaybackFailure::MusicUnavailable),
        ),
        ("not found", failed(PlaybackFailure::NotFound)),
        ("not playable", failed(PlaybackFailure::NotPlayable)),
        ("live", failed(PlaybackFailure::Live)),
        ("adults only", failed(PlaybackFailure::AdultsOnly)),
        ("too long", failed(PlaybackFailure::TooLong)),
        ("queue full", failed(PlaybackFailure::QueueFull)),
        ("rate limited", failed(PlaybackFailure::RateLimited)),
        (
            "youtube refuses",
            failed(PlaybackFailure::YoutubeRefuses { retry_in_ms }),
        ),
        (
            "youtube unavailable",
            failed(PlaybackFailure::YoutubeUnavailable),
        ),
        (
            "no longer allowed",
            failed(PlaybackFailure::NoLongerAllowed),
        ),
    ]
}

fn queue() -> Examples<M> {
    let changed = |change| {
        ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
            channel_id: id(5),
            media: PlaybackMedia::Music,
            change,
        })
    };
    let moved = |before| {
        changed(PlaybackQueueChange::Moved {
            entry_id: id(70),
            before,
        })
    };
    let entries = list(vec![queued(72), queued(73)]);
    vec![
        (
            "replaced",
            changed(PlaybackQueueChange::Replaced { entries }),
        ),
        (
            "added",
            changed(PlaybackQueueChange::Added {
                entries: list(vec![queued(74)]),
            }),
        ),
        (
            "removed",
            changed(PlaybackQueueChange::Removed {
                entry_ids: list(ids(&[72, 73])),
            }),
        ),
        ("moved", moved(Some(id(72)))),
        ("moved to the end", moved(None)),
        (
            "",
            ServerMessage::Playback(PlaybackEvent::PlaybackStopped {
                channel_id: id(5),
                reason: PlaybackStopReason::MusicLost,
                removed: int(3),
            }),
        ),
        (
            "",
            ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                request_id: REQUEST,
                position: int(2),
                added: int(12),
                requested: 340,
            }),
        ),
        (
            "",
            ServerMessage::Playback(PlaybackEvent::PlaybackSearchResults {
                request_id: REQUEST,
                results: list(vec![PlaybackResult {
                    video_id: text("abcdefghijk"),
                    title: text("Une valse"),
                    channel: text("Une chaîne"),
                    duration_ms: int(212_000),
                }]),
            }),
        ),
    ]
}

fn companion() -> Examples<M> {
    let status = |state, companion| {
        ServerMessage::Playback(PlaybackEvent::PlaybackStatus { state, companion })
    };
    let degraded = |yt_dlp: Option<&str>, reason| {
        let companion = CompanionState::Degraded {
            version: text("0.17.0"),
            yt_dlp: yt_dlp.map(text),
            reason,
        };
        status(FeatureState::Enabled, companion)
    };
    let retry_in_ms = int(900_000);
    vec![
        (
            "not configured",
            status(FeatureState::Disabled, CompanionState::NotConfigured),
        ),
        (
            "absent",
            status(FeatureState::Enabled, CompanionState::Absent),
        ),
        (
            "ready",
            status(
                FeatureState::Enabled,
                CompanionState::Ready {
                    version: text("0.17.0"),
                    yt_dlp: text("2026.12.01"),
                },
            ),
        ),
        (
            "extractor missing",
            degraded(None, CompanionFault::ExtractorMissing),
        ),
        (
            "extractor broken",
            degraded(Some("2026.12.01"), CompanionFault::ExtractorBroken),
        ),
        (
            "youtube refuses",
            degraded(
                Some("2026.12.01"),
                CompanionFault::YoutubeRefuses { retry_in_ms },
            ),
        ),
        (
            "update failed",
            degraded(Some("2026.12.01"), CompanionFault::UpdateFailed),
        ),
        (
            "disk full",
            degraded(Some("2026.12.01"), CompanionFault::DiskFull),
        ),
    ]
}
