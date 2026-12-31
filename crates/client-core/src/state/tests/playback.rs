//! Music and videos of the voice channels (F514 to F543).

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelPlayback, CompanionState, CurrentPlayback, FeatureState, PlaybackClock, PlaybackEntry,
    PlaybackEvent, PlaybackMedia, PlaybackPage, PlaybackPosition, PlaybackQueueChange,
    PlaybackRequester, PlaybackSpeed, PlaybackState, PreviewTitle, ProfileEvent, RemovedEntries,
    VideoId, VoiceLeaveReason,
};

use super::*;

fn entry(value: u64) -> PlaybackEntry {
    PlaybackEntry {
        entry_id: id(value),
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
        note: None,
        hold: None,
    }
}

const MUSIC: PlaybackMedia = PlaybackMedia::Music;
const VIDEO: PlaybackMedia = PlaybackMedia::Video;

fn says(media: PlaybackMedia, current: Option<CurrentPlayback>) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
        channel_id: id(3),
        media,
        current,
    })
}

fn changed(current: Option<CurrentPlayback>) -> ServerMessage {
    says(VIDEO, current)
}

fn queue_says(media: PlaybackMedia, change: PlaybackQueueChange) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
        channel_id: id(3),
        media,
        change,
    })
}

fn page(entries: &[u64]) -> PlaybackPage {
    PlaybackPage::new(entries.iter().map(|one| entry(*one)).collect()).unwrap()
}

fn replaced(media: PlaybackMedia, entries: &[u64]) -> ServerMessage {
    let entries = page(entries);
    queue_says(media, PlaybackQueueChange::Replaced { entries })
}

/// Both queues: these videos, and no music.
fn queued(state: &mut ServerState, videos: &[u64]) {
    state.apply(&replaced(MUSIC, &[]));
    state.apply(&replaced(VIDEO, videos));
}

/// What waits in this queue, in order.
fn waiting(state: &ServerState, media: PlaybackMedia) -> Option<Vec<u64>> {
    let queue = state.playback_queue(id(3), media)?;
    Some(queue.iter().map(|entry| entry.entry_id.get()).collect())
}

/// F519: music and videos are told apart: that nothing more plays or waits of
/// one says nothing of the other.
#[test]
fn a_null_of_one_kind_does_not_erase_the_other() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    for (gone, stays) in [(MUSIC, VIDEO), (VIDEO, MUSIC)] {
        for first in [gone, stays] {
            state.apply(&says(first, Some(current(7, 0))));
        }
        state.apply(&says(MUSIC, Some(current(7, 0))));
        state.apply(&says(VIDEO, Some(current(8, 0))));
        state.apply(&replaced(MUSIC, &[9]));
        state.apply(&replaced(VIDEO, &[10]));
        state.apply(&says(gone, None));
        state.apply(&replaced(gone, &[]));
        let playing = state.playing(id(3), stays).unwrap();
        let (number, waits) = if stays == MUSIC { (7, 9) } else { (8, 10) };
        assert_eq!((playing.media, playing.entry.entry_id), (stays, id(number)));
        assert_eq!(state.playing(id(3), gone), None);
        assert_eq!(state.all_playing(id(3)).count(), 1);
        assert_eq!(waiting(&state, stays), Some(vec![waits]));
        assert_eq!(waiting(&state, gone), Some(vec![]));
    }
    state.apply(&says(MUSIC, None));
    assert_eq!(state.all_playing(id(3)).count(), 0);
    // The two of a snapshot, each in its place.
    let mut welcome = voice_welcome();
    welcome.server.playbacks = [(MUSIC, 7), (VIDEO, 8)]
        .map(|(media, number)| ChannelPlayback {
            channel_id: id(3),
            media,
            current: current(number, 0),
        })
        .to_vec();
    let mut state = ServerState::from_welcome(&welcome);
    state.apply(&says(VIDEO, None));
    assert_eq!(state.playing(id(3), VIDEO), None);
    assert_eq!(state.playing(id(3), MUSIC).unwrap().entry.entry_id, id(7));
}

/// F519: the four changes of a queue; one that I never received whole is
/// unknown, and a difference with it says nothing.
#[test]
fn the_changes_of_a_queue_are_applied() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    let added = |entries| PlaybackQueueChange::Added {
        entries: page(entries),
    };
    let moved = |entry, before: Option<u64>| PlaybackQueueChange::Moved {
        entry_id: id(entry),
        before: before.map(id),
    };
    let removed = PlaybackQueueChange::Removed {
        entry_ids: RemovedEntries::new(vec![id(2)]).unwrap(),
    };
    for change in [added(&[1]), moved(1, None), removed.clone()] {
        state.apply(&queue_says(VIDEO, change));
        assert_eq!(waiting(&state, VIDEO), None, "never received");
    }
    let shown = |numbers: &[u64]| Some(numbers.to_vec());
    state.apply(&replaced(MUSIC, &[5]));
    assert_eq!(waiting(&state, VIDEO), None, "the other one was received");
    state.apply(&replaced(VIDEO, &[1, 2]));
    for (change, expected) in [
        (added(&[3, 4]), &[1, 2, 3, 4][..]),
        (moved(4, Some(1)), &[4, 1, 2, 3]),
        (moved(1, None), &[4, 2, 3, 1]),
        (removed, &[4, 3, 1]),
    ] {
        state.apply(&queue_says(VIDEO, change));
        assert_eq!(waiting(&state, VIDEO), shown(expected));
    }
    state.apply(&replaced(VIDEO, &[6]));
    assert_eq!(waiting(&state, VIDEO), shown(&[6]));
    assert_eq!(waiting(&state, MUSIC), shown(&[5]), "never touched");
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
        media: VIDEO,
        current: current(7, 61_000),
    }];
    let mut state = ServerState::from_welcome_at(&welcome, start);
    let playing = state.playing(id(3), VIDEO).unwrap();
    assert_eq!(playing.entry.entry_id, id(7));
    assert_eq!(playing.clock.heard_at, start);
    assert_eq!(playing.clock.clock.position_ms.get(), 61_000);

    let later = start + Duration::from_secs(9);
    state.apply_at(&changed(Some(current(8, 0))), later);
    let playing = state.playing(id(3), VIDEO).unwrap();
    assert_eq!(
        (playing.entry.entry_id, playing.clock.heard_at),
        (id(8), later)
    );
    assert_eq!(state.playing(id(2), VIDEO), None);

    state.apply_at(&changed(None), later);
    assert_eq!(state.playing(id(3), VIDEO), None);
}

/// F280: a renamed member: what they asked for shows their new nickname, even
/// if it was sent before and arrives after; the server sends nothing again.
#[test]
fn the_entries_follow_a_rename() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    state.apply(&changed(Some(current(7, 0))));
    queued(&mut state, &[8, 9]);
    let rename = |user| {
        ServerMessage::Profile(ProfileEvent::NicknameChanged {
            user_id: id(user),
            nickname: Nickname::new("nouveau").unwrap(),
        })
    };
    let names = |state: &ServerState| -> Vec<String> {
        let playing = state.playing(id(3), VIDEO).map(|playing| &playing.entry);
        let queue = state.playback_queue(id(3), VIDEO).unwrap();
        let all = playing.into_iter().chain(queue);
        all.map(|entry| entry.requester.nickname.to_string())
            .collect()
    };
    // Someone else, who asked for nothing.
    state.apply(&rename(5));
    assert_eq!(names(&state), ["moi"; 3]);
    state.apply(&rename(1));
    assert_eq!(names(&state), ["nouveau"; 3]);
    let entries = page(&[10]);
    state.apply(&queue_says(VIDEO, PlaybackQueueChange::Added { entries }));
    assert_eq!(names(&state), ["nouveau"; 4]);
    assert_eq!(waiting(&state, VIDEO), Some(vec![8, 9, 10]));
}

/// F543: a refreshed view brings the playbacks, not the queues, which stay.
#[test]
fn a_refreshed_view_keeps_the_queue() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    queued(&mut state, &[8, 9]);
    let mut server = voice_welcome().server;
    server.voice_states = vec![disvoice_protocol::VoiceState {
        user_id: id(1),
        channel_id: id(3),
        ..server.voice_states[0]
    }];
    server.playbacks = vec![ChannelPlayback {
        channel_id: id(3),
        media: VIDEO,
        current: current(7, 0),
    }];
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert!(state.playing(id(3), VIDEO).is_some());
    assert_eq!(waiting(&state, VIDEO), Some(vec![8, 9]));
}

/// F543: the queue is no longer told to a member who left the channel; an
/// admin keeps it.
#[test]
fn a_queue_no_longer_told_is_forgotten() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    queued(&mut state, &[8]);
    // Someone else leaves: nothing changes for me.
    state.apply(&left(5));
    assert!(state.playback_queue(id(3), VIDEO).is_some());
    state.apply(&left(1));
    assert_eq!(state.playback_queue(id(3), VIDEO), None);

    let mut admin = voice_welcome();
    admin.server.roles = crate::state::role::fixtures::roles(Role::Admin);
    let mut state = ServerState::from_welcome(&admin);
    queued(&mut state, &[8]);
    state.apply(&left(1));
    assert!(state.playback_queue(id(3), VIDEO).is_some());
    // Demoted, outside the channel: no longer told.
    state.apply(&crate::state::role::fixtures::my_role(Role::Member));
    assert_eq!(state.playback_queue(id(3), VIDEO), None);
}

/// A deleted channel takes what it played with it.
#[test]
fn a_gone_channel_plays_nothing() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(1, 3));
    state.apply(&changed(Some(current(7, 0))));
    queued(&mut state, &[]);
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1)],
    });
    assert_eq!(state.playing(id(3), VIDEO), None);
    assert_eq!(state.playback_queue(id(3), VIDEO), None);
}

/// F546: the state of the music program is told to the admins only: a member
/// again, I no longer have it.
#[test]
fn the_music_program_is_for_the_admins() {
    let mut admin = voice_welcome();
    admin.server.roles = crate::state::role::fixtures::roles(Role::Admin);
    let mut state = ServerState::from_welcome(&admin);
    assert_eq!(state.music_program(), None);
    state.apply(&ServerMessage::Playback(PlaybackEvent::PlaybackStatus {
        state: FeatureState::Enabled,
        companion: CompanionState::Absent,
    }));
    assert_eq!(state.music_program(), Some(&CompanionState::Absent));
    state.apply(&crate::state::role::fixtures::my_role(Role::Member));
    assert_eq!(state.music_program(), None);
}

/// F539: the message of the video that plays leads to its channel, whether it
/// was told in the snapshot or since; that of the music leads nowhere.
#[test]
fn a_note_leads_to_the_channel_of_its_video() {
    let noted = |note| CurrentPlayback {
        note: Some(id(note)),
        ..current(7, 0)
    };
    let mut welcome = voice_welcome();
    welcome.server.playbacks = vec![ChannelPlayback {
        channel_id: id(3),
        media: VIDEO,
        current: noted(50),
    }];
    let mut state = ServerState::from_welcome(&welcome);
    assert_eq!(state.video_of_note(id(50)), Some(id(3)));
    assert_eq!(state.video_of_note(id(51)), None);
    state.apply(&says(MUSIC, Some(noted(51))));
    assert_eq!(state.video_of_note(id(51)), None, "music");
    state.apply(&changed(Some(noted(52))));
    assert_eq!(state.video_of_note(id(50)), None, "over");
    assert_eq!(state.video_of_note(id(52)), Some(id(3)));
}
