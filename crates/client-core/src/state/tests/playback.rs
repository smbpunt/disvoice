//! Music and videos of the voice channels (F514 to F543).

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelPlayback, CompanionState, CurrentPlayback, FeatureState, PlaybackClock, PlaybackEntry,
    PlaybackEvent, PlaybackMedia, PlaybackPosition, PlaybackQueue, PlaybackRequester,
    PlaybackSpeed, PlaybackState, PlaybackVolume, PreviewTitle, VideoId, VoiceLeaveReason,
};

use super::*;

fn entry(value: u64) -> PlaybackEntry {
    PlaybackEntry {
        entry_id: id(value),
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new("Un titre").unwrap(),
        requester: PlaybackRequester {
            user_id: id(1),
            nickname: Nickname::new("moi").unwrap(),
        },
        duration_ms: None,
    }
}

fn current(value: u64, position_ms: u64) -> CurrentPlayback {
    CurrentPlayback {
        entry: entry(value),
        clock: PlaybackClock {
            state: PlaybackState::Playing,
            position_ms: PlaybackPosition::new(position_ms).unwrap(),
            speed: PlaybackSpeed::Normal,
        },
    }
}

fn changed(channel: u64, current: Option<CurrentPlayback>) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
        channel_id: id(channel),
        current,
    })
}

fn queued(channel: u64, volume: u64, entries: &[u64]) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
        channel_id: id(channel),
        volume: PlaybackVolume::new(volume).unwrap(),
        entries: PlaybackQueue::new(entries.iter().map(|one| entry(*one)).collect()).unwrap(),
    })
}

fn left(user: u64) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id: id(user),
        channel_id: id(3),
        reason: VoiceLeaveReason::Left,
    }
}

/// F534: the position is the one of the sending, tied to the arrival, for the
/// snapshot as for a change.
#[test]
fn a_clock_is_tied_to_its_arrival() {
    let start = Instant::now();
    let mut welcome = voice_welcome();
    welcome.server.playbacks = vec![ChannelPlayback {
        channel_id: id(3),
        current: current(7, 61_000),
    }];
    let mut state = ServerState::from_welcome_at(&welcome, start);
    let playing = state.playing(id(3)).unwrap();
    assert_eq!(playing.entry.entry_id, id(7));
    assert_eq!(playing.clock.heard_at, start);
    assert_eq!(playing.clock.clock.position_ms.get(), 61_000);

    let later = start + Duration::from_secs(9);
    state.apply_at(&changed(3, Some(current(8, 0))), later);
    let playing = state.playing(id(3)).unwrap();
    assert_eq!(
        (playing.entry.entry_id, playing.clock.heard_at),
        (id(8), later)
    );
    assert_eq!(state.playing(id(2)), None);

    state.apply_at(&changed(3, None), later);
    assert_eq!(state.playing(id(3)), None);
}

/// F543: a refreshed view brings the playbacks, not the queues, which stay.
#[test]
fn a_refreshed_view_keeps_the_queue() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    state.apply(&queued(3, 40, &[8, 9]));
    let mut server = voice_welcome().server;
    server.voice_states = vec![disvoice_protocol::VoiceState {
        user_id: id(1),
        channel_id: id(3),
        ..server.voice_states[0]
    }];
    server.playbacks = vec![ChannelPlayback {
        channel_id: id(3),
        current: current(7, 0),
    }];
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert!(state.playing(id(3)).is_some());
    let queue = state.playback_queue(id(3)).unwrap();
    assert_eq!(queue.volume.get(), 40);
    let waiting: Vec<_> = queue.entries.iter().map(|one| one.entry_id).collect();
    assert_eq!(waiting, [id(8), id(9)]);
}

/// F543: the queue is no longer told to a member who left the channel; an
/// admin keeps it.
#[test]
fn a_queue_no_longer_told_is_forgotten() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    state.apply(&queued(3, 100, &[8]));
    // Someone else leaves: nothing changes for me.
    state.apply(&left(5));
    assert!(state.playback_queue(id(3)).is_some());
    state.apply(&left(1));
    assert_eq!(state.playback_queue(id(3)), None);

    let mut admin = voice_welcome();
    admin.role = Role::Admin;
    let mut state = ServerState::from_welcome(&admin);
    state.apply(&queued(3, 100, &[8]));
    state.apply(&left(1));
    assert!(state.playback_queue(id(3)).is_some());
    // Demoted, outside the channel: no longer told.
    state.apply(&ServerMessage::RoleChanged {
        user_id: id(1),
        role: Role::Member,
    });
    assert_eq!(state.playback_queue(id(3)), None);
}

/// A deleted channel takes what it played with it.
#[test]
fn a_gone_channel_plays_nothing() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    state.apply(&changed(3, Some(current(7, 0))));
    state.apply(&queued(3, 100, &[]));
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1)],
    });
    assert_eq!(state.playing(id(3)), None);
    assert_eq!(state.playback_queue(id(3)), None);
}

/// F546: the state of the music program is told to the admins only: a member
/// again, I no longer have it.
#[test]
fn the_music_program_is_for_the_admins() {
    let mut admin = voice_welcome();
    admin.role = Role::Admin;
    let mut state = ServerState::from_welcome(&admin);
    assert_eq!(state.music_program(), None);
    state.apply(&ServerMessage::Playback(PlaybackEvent::PlaybackStatus {
        state: FeatureState::Enabled,
        companion: CompanionState::Absent,
    }));
    assert_eq!(state.music_program(), Some(&CompanionState::Absent));
    state.apply(&ServerMessage::RoleChanged {
        user_id: id(1),
        role: Role::Member,
    });
    assert_eq!(state.music_program(), None);
}
