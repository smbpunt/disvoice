//! Launches with the music program connected (F515, F516, F519, F520): a piece
//! of music, a video whose duration is known at once, what is refused at the
//! launch, and what becomes of a piece whose sound does not come.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use common::fake_site::Route;
use disvoice_protocol::PlaybackFailure::{
    self, AdultsOnly, Live, MusicUnavailable, NoLongerAllowed, NotFound, NotPlayable, RateLimited,
    TooLong,
};
use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{
    ErrorCode, MessageContent, PlaybackAction, PlaybackMedia, PlaybackNote, PlaybackOutcome,
    PlaybackPolicy, PlaybackState, PlaybackTarget, ServerMessage, VideoId,
};
use music_common::{accepted, connected, failed, lasts, launched, music, pass, queued};
use play_common::{Refused, at, control, join, launch, leave, plays, video, watch};
use playback_common::{ON, set_right, switch};
use youtube_common::oembed_path;

/// Every failure of the program, and what is told of it for a piece of music.
const FAILURES: [(CompanionFailure, PlaybackFailure); 8] = [
    (CompanionFailure::NotFound, NotFound),
    (CompanionFailure::NotPlayable, NotPlayable),
    (CompanionFailure::Live, Live),
    (CompanionFailure::AdultsOnly, AdultsOnly),
    (CompanionFailure::TooLong, TooLong),
    (CompanionFailure::UnsupportedAudio, NotPlayable),
    (
        CompanionFailure::YoutubeUnavailable,
        PlaybackFailure::YoutubeUnavailable,
    ),
    (CompanionFailure::Internal, MusicUnavailable),
];

/// F515, F547: a piece of music goes through the program alone, told the video
/// and nothing else; its title is cleaned, its duration known.
#[tokio::test]
async fn a_piece_of_music_is_launched() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let id = accepted(&mut alice, music(text, "-aaaaaaaaa_")).await;
    let sent = program.next_text().await.unwrap();
    assert_eq!(
        sent,
        r#"{"type":"describe","request_id":1,"video_id":"-aaaaaaaaa_"}"#
    );
    let answer = r#"{"type":"described","request_id":1,"title":"<i>Une</i> \u202echanson","duration_ms":60000}"#;
    program.send_raw(answer.into()).await;
    assert_eq!(queued(&mut alice, id).await, Ok((0, 1, 1)));
    // The longest that is taken.
    let id = accepted(&mut alice, music(text, "bbbbbbbbbbb")).await;
    program.describe("Un concert", 6 * 3600).await;
    assert_eq!(queued(&mut alice, id).await, Ok((1, 1, 1)));

    let shown = bench.music(salon).await;
    assert_eq!(shown.titles(), ["<i>Une</i> chanson", "Un concert"]);
    let entry = shown.current.unwrap().entry;
    assert_eq!(entry.duration_ms, Some(lasts(60)));
    assert_eq!(entry.requester.user_id, alice.user_id);
    assert_eq!(bench.youtube.paths(), Vec::<String>::new());
    bench.server.shutdown().await;
}

/// F519, F520: too long for music, or refused by YouTube: each reason is told
/// and nothing is added.
#[tokio::test]
async fn a_piece_that_cannot_play_is_refused_at_once() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    for (reason, told) in FAILURES {
        bench.clock.advance_seconds(7);
        let id = accepted(&mut alice, music(text, "aaaaaaaaaaa")).await;
        let (number, _) = program.asked_video().await;
        program.send(&failed(number, reason)).await;
        assert_eq!(queued(&mut alice, id).await, Err(told), "{reason:?}");
    }
    let id = accepted(&mut alice, music(text, "aaaaaaaaaaa")).await;
    program.describe("Un marathon", 6 * 3600 + 1).await;
    assert_eq!(queued(&mut alice, id).await, Err(TooLong));
    assert_eq!(bench.music(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F515, F520: a video asks YouTube for its title and the program for its
/// duration; what the program is sure of refuses it, the rest does not.
#[tokio::test]
async fn a_video_is_checked_by_the_program_too() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let watched = |video_id: VideoId| video(text, PlaybackTarget::Video { video_id });
    let video_id = bench.youtube.video("Du lecteur");
    let id = accepted(&mut alice, watched(video_id.clone())).await;
    program.describe("Du programme", 7 * 3600).await;
    assert_eq!(queued(&mut alice, id).await, Ok((0, 1, 1)));
    let shown = bench.state(salon).await.current.unwrap().entry;
    assert_eq!(shown.title.as_str(), "Du lecteur");
    assert_eq!(shown.duration_ms, Some(lasts(7 * 3600)));
    assert_eq!(bench.youtube.paths(), [oembed_path(&video_id)]);

    let mut place = 1;
    for (reason, told) in FAILURES {
        bench.clock.advance_seconds(7);
        let video_id = bench.youtube.video("Du lecteur");
        let id = accepted(&mut alice, watched(video_id)).await;
        let (number, _) = program.asked_video().await;
        program.send(&failed(number, reason)).await;
        let expected = match told {
            NotFound | Live | AdultsOnly | TooLong => Err(told),
            _ => {
                place += 1;
                Ok((place - 1, 1, 1))
            }
        };
        assert_eq!(queued(&mut alice, id).await, expected, "{reason:?}");
    }
    let shown = bench.state(salon).await;
    assert!(
        shown
            .waiting
            .iter()
            .all(|entry| entry.duration_ms.is_none())
    );

    // Refused by its author: the requester does not wait for the program.
    let video_id = bench.youtube.answering(Route::status(401));
    let id = accepted(&mut alice, watched(video_id)).await;
    assert_eq!(queued(&mut alice, id).await, Err(NotPlayable));
    bench.server.shutdown().await;
}

/// F545: a program that is stuck, or leaves, does not stop the videos.
#[tokio::test]
async fn a_video_does_not_wait_long_for_the_program() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let new_video = |title: &str| {
        let video_id = bench.youtube.video(title);
        video(text, PlaybackTarget::Video { video_id })
    };
    let (first, second) = (new_video("Première"), new_video("Deuxième"));
    let id = accepted(&mut alice, first).await;
    program.asked_video().await;
    pass(&mut bench, &mut program, 14).await;
    assert_eq!(bench.music(salon).await.current, None);
    pass(&mut bench, &mut program, 1).await;
    assert_eq!(queued(&mut alice, id).await, Ok((0, 1, 1)));
    let id = accepted(&mut alice, second).await;
    program.asked_video().await;
    drop(program);
    assert_eq!(queued(&mut alice, id).await, Ok((1, 1, 1)));
    bench.server.shutdown().await;
}

/// F516, F541: the rights are those of a video, before the program is asked
/// anything, then again once it answered.
#[tokio::test]
async fn the_rights_are_those_of_a_video() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.member("alice").await;
    let request = || music(text, "aaaaaaaaaaa");
    let refused = |error| Err(Refused::Error(error));
    let (got, _) = launch(&mut alice, request()).await;
    assert_eq!(got, refused(ErrorCode::InvalidState), "out of voice");
    join(&mut alice, salon).await.unwrap();
    let admins = PlaybackPolicy::Admins;
    set_right(&mut bench.root, salon, admins).await.unwrap();
    let (got, _) = launch(&mut alice, request()).await;
    assert_eq!(got, refused(ErrorCode::Forbidden));
    let everyone = PlaybackPolicy::Everyone;
    set_right(&mut bench.root, salon, everyone).await.unwrap();
    let off = playback_common::OFF;
    switch(&mut bench.root, off).await.unwrap();
    for request in [request(), music_common::search("une chanson")] {
        let (got, _) = launch(&mut alice, request).await;
        assert_eq!(got, refused(ErrorCode::InvalidState), "switched off");
    }
    switch(&mut bench.root, ON).await.unwrap();
    assert!(program.idle().await);

    let id = accepted(&mut alice, request()).await;
    leave(&mut alice).await;
    program.describe("Une chanson", 60).await;
    assert_eq!(queued(&mut alice, id).await, Err(NoLongerAllowed));
    assert_eq!(bench.music(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F519: music, videos and playlists count together, ten a minute.
#[tokio::test]
async fn the_eleventh_launch_of_the_minute_reaches_no_program() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    for place in 0..9 {
        let id = accepted(&mut alice, music(text, "aaaaaaaaaaa")).await;
        program.describe("Une chanson", 60).await;
        assert_eq!(queued(&mut alice, id).await, Ok((place, 1, 1)));
    }
    let listed = || music_common::start(text, PlaybackMedia::Music, music_common::playlist());
    let id = accepted(&mut alice, listed()).await;
    program.list(&[Some(60); 3], 3).await;
    assert_eq!(queued(&mut alice, id).await, Ok((9, 3, 3)));
    for request in [music(text, "aaaaaaaaaaa"), listed()] {
        let id = accepted(&mut alice, request).await;
        assert_eq!(queued(&mut alice, id).await, Err(RateLimited));
    }
    assert!(program.idle().await);
    assert_eq!(bench.music(salon).await.titles().len(), 12);
    bench.server.shutdown().await;
}

/// F521: a piece of music whose sound does not come never says that it plays;
/// it is given up after five minutes and a half, with a note, and its queue goes on; the
/// video of the channel plays all along.
#[tokio::test]
async fn a_piece_without_sound_does_not_block_the_queue() {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut reader = bench.member("bob").await;
    for (media, title, place) in [
        (PlaybackMedia::Music, "Une chanson", 0),
        (PlaybackMedia::Music, "Une autre", 1),
        (PlaybackMedia::Video, "Une vidéo", 0),
    ] {
        let queued = launched(&bench, &mut program, &mut alice, (media, title)).await;
        assert_eq!(queued, Ok((place, 1, 1)));
    }
    let [_, video] = bench.both(salon).await;
    watch(&mut alice, video.id()).await.unwrap();
    plays(&mut alice, video.id(), 600, 0).await.unwrap();

    pass(&mut bench, &mut program, 329).await;
    let [music, _] = bench.both(salon).await;
    assert_eq!(music.titles(), ["Une chanson", "Une autre"]);
    assert_eq!(music.at(), (PlaybackState::Loading, 0));
    pass(&mut bench, &mut program, 1).await;
    let [music, _] = bench.both(salon).await;
    assert_eq!(music.titles(), ["Une autre"]);
    // Paused, nobody is waiting for it.
    let position_ms = at(0);
    let pause = PlaybackAction::Pause { position_ms };
    control(&mut alice, music.id(), pause).await.unwrap();
    pass(&mut bench, &mut program, 100).await;
    let [later, _] = bench.both(salon).await;
    assert_eq!(later.id(), music.id());
    // Back to its start: it has to last until the end of the test.
    let again = PlaybackAction::Seek { position_ms };
    control(&mut alice, video.id(), again).await.unwrap();
    let resume = PlaybackAction::Resume { position_ms };
    control(&mut alice, music.id(), resume).await.unwrap();
    pass(&mut bench, &mut program, 330).await;

    let [music, video] = bench.both(salon).await;
    assert_eq!(music.current, None);
    assert_eq!(video.titles(), ["Une vidéo"]);
    assert_eq!(video.at(), (PlaybackState::Playing, 330));
    let mut left = Vec::new();
    while left.len() < 3 {
        if let ServerMessage::MessageCreated { message } = reader.next().await
            && let MessageContent::Playback(note) = message.content
        {
            let PlaybackNote::Entry(note) = note else {
                panic!("note of an entry expected: {note:?}")
            };
            left.push((note.title.as_str().to_owned(), note.media, note.outcome));
        }
    }
    let expected = [
        ("Une vidéo", PlaybackMedia::Video, PlaybackOutcome::Launched),
        ("Une chanson", PlaybackMedia::Music, PlaybackOutcome::Failed),
        ("Une autre", PlaybackMedia::Music, PlaybackOutcome::Failed),
    ];
    assert_eq!(left, expected.map(|(t, m, o)| (t.to_owned(), m, o)));
    bench.server.shutdown().await;
}
