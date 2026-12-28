//! F554: the sound « Vidéo lancée », to the others of the channel, only where
//! no video played, whatever the music does.

use disvoice_protocol::{ChannelAudience, Status, VoiceLeaveReason};

use super::super::alerts::{JEUX, cues, in_salon, notice, voice_left, with_voice_channel};
use super::super::welcome;
use super::*;
use crate::app::intent::{CueIntent, ProfileIntent};
use crate::audio::{CueCategory, CueKind};
use crate::state::ServerState;

const RINGS: [CueKind; 1] = [CueKind::VideoLaunched];

/// The server says what the voice channel `room` plays; the sounds made.
/// `None`: it says it of the videos and of the music.
fn says_in(harness: &mut Harness, room: u64, item: Option<Item>) -> Vec<CueKind> {
    let events = match item {
        Some(item) => vec![started(current_in(room, item, PlaybackState::Playing, 0))],
        None => PlaybackMedia::ALL.map(|media| ended(room, media)).to_vec(),
    };
    let mut heard = Vec::new();
    for event in events {
        heard.extend(cues(&harness.message(A, ServerMessage::Playback(event))));
    }
    heard
}

fn says(harness: &mut Harness, entry: Option<Item>) -> Vec<CueKind> {
    says_in(harness, SALON, entry)
}

fn video(id: u64, requester: u64) -> Option<Item> {
    Some(item(id, PlaybackMedia::Video, requester))
}

fn music(id: u64) -> Option<Item> {
    Some(item(id, PlaybackMedia::Music, BOB))
}

/// In the room, where the server said that nothing plays.
fn quiet() -> Harness {
    let mut harness = in_salon(Role::Member);
    assert!(says(&mut harness, None).is_empty());
    harness
}

#[test]
fn three_videos_in_a_row_make_one_sound() {
    let mut harness = quiet();
    assert_eq!(says(&mut harness, video(1, BOB)), RINGS);
    assert!(says(&mut harness, video(1, BOB)).is_empty(), "its clock");
    assert!(says(&mut harness, video(2, BOB)).is_empty());
    assert!(says(&mut harness, video(3, 3)).is_empty());
    assert_eq!(notice(&harness), None);
    // The queue ended: the next one is heard again.
    assert!(says(&mut harness, None).is_empty());
    assert_eq!(says(&mut harness, video(4, BOB)), RINGS);
}

#[test]
fn neither_mine_nor_the_music_makes_a_sound() {
    let mut harness = quiet();
    assert!(says(&mut harness, video(1, ME)).is_empty(), "mine");
    assert!(says(&mut harness, video(2, BOB)).is_empty(), "after mine");
    let mut harness = quiet();
    assert!(says(&mut harness, music(1)).is_empty(), "music");
}

/// F554: a music that plays does not silence the video launched, and what
/// becomes of it afterwards is not heard.
#[test]
fn a_video_is_heard_even_while_a_music_plays() {
    let mut harness = quiet();
    assert!(says(&mut harness, music(1)).is_empty());
    assert_eq!(says(&mut harness, video(2, BOB)), RINGS);
    assert!(says(&mut harness, music(3)).is_empty(), "the next music");
    assert!(
        says(&mut harness, video(4, BOB)).is_empty(),
        "the next video"
    );
    // The music told on arrival says nothing of the videos, still unknown.
    let mut harness = in_salon(Role::Member);
    assert!(says(&mut harness, music(1)).is_empty());
    assert!(
        says(&mut harness, video(2, BOB)).is_empty(),
        "already there"
    );
}

/// F519: the end of a music, said once the video plays, is not the end of the
/// videos: the video said again is not a launch.
#[test]
fn the_end_of_the_music_is_not_that_of_the_videos() {
    let mut harness = quiet();
    let mut told = |event| cues(&harness.message(A, ServerMessage::Playback(event)));
    let video = |id| {
        let video = item(id, PlaybackMedia::Video, BOB);
        started(current(video, PlaybackState::Playing, 0))
    };
    assert_eq!(told(video(1)), RINGS);
    assert!(told(ended(SALON, PlaybackMedia::Music)).is_empty());
    assert!(told(video(2)).is_empty(), "a video already played");
    assert!(told(ended(SALON, PlaybackMedia::Video)).is_empty());
    assert_eq!(told(video(3)), RINGS);
}

/// What already played when I come is not heard, by any way of coming.
#[test]
fn what_already_played_on_arrival_is_silent() {
    let mut harness = in_salon(Role::Member);
    assert!(says(&mut harness, video(1, BOB)).is_empty());
    assert!(says(&mut harness, video(2, BOB)).is_empty());
    // Gone and back.
    let mut harness = quiet();
    harness.intent(Intent::LeaveVoice);
    harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Left));
    assert!(says(&mut harness, video(1, BOB)).is_empty(), "out of voice");
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
    assert!(says(&mut harness, video(1, BOB)).is_empty(), "back");
}

#[test]
fn another_channel_is_silent_and_a_move_starts_afresh() {
    let mut harness = quiet();
    with_voice_channel(&mut harness, ChannelAudience::Everyone);
    assert!(says_in(&mut harness, JEUX, None).is_empty());
    assert!(says_in(&mut harness, JEUX, video(1, BOB)).is_empty());
    harness.states.voice = Some((A, channel(JEUX)));
    let moved = ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    };
    harness.message(A, moved);
    assert!(says_in(&mut harness, JEUX, video(1, BOB)).is_empty());
    assert!(says_in(&mut harness, JEUX, None).is_empty());
    assert_eq!(says_in(&mut harness, JEUX, video(2, BOB)), RINGS);
}

/// Connected again, what is told first is what was there before.
#[test]
fn a_reconnection_is_silent() {
    let mut harness = quiet();
    let state = ServerState::from_welcome(&welcome("Un", Role::Member));
    harness.states.servers.insert(A, state);
    harness.event(A, ServerEventKind::Synchronized);
    harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
    assert!(says(&mut harness, video(1, BOB)).is_empty());
    assert!(says(&mut harness, None).is_empty());
    assert_eq!(says(&mut harness, video(2, BOB)), RINGS);
}

/// Its switch, its category and "Do not disturb" silence it, as the others.
#[test]
fn it_follows_the_settings_of_the_sounds() {
    let kind = CueKind::VideoLaunched;
    assert_eq!(kind.category(), CueCategory::ScreenShare);
    let choices = [
        Intent::Cues(CueIntent::ToggleCue(kind)),
        Intent::Cues(CueIntent::ToggleCategory(CueCategory::ScreenShare)),
        Intent::Profile(ProfileIntent::ChooseStatus(Status::DoNotDisturb)),
    ];
    for choice in choices {
        let mut harness = quiet();
        harness.intent(choice.clone());
        assert!(says(&mut harness, video(1, BOB)).is_empty(), "{choice:?}");
    }
}
