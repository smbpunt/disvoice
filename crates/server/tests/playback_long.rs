//! Long queues against a real server and the music program: how those who
//! follow them are told, and their order (F519, F562).

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::PlaybackMedia::{self, Music, Video};
use disvoice_protocol::companion::{CompanionFailure, ListedVideo};
use disvoice_protocol::{
    ChannelId, ErrorCode, MAX_PREVIEW_TITLE_CHARS, PlaybackAction, PlaybackEntryId, PlaybackEvent,
    PlaybackFailure, PlaybackQueue, PlaybackQueueChange, PlaybackRequest, ServerMessage,
};
use files_common::Session;
use music_common::{
    Program, accepted, connected, failed, launched, parts, pass, playlist, queued, start, text,
    videos,
};
use play_common::{Bench, ask, join, playback_events};

/// The differences told of the queue of this kind, and no other message
/// about it.
fn changes(messages: &[ServerMessage], of: PlaybackMedia) -> Vec<PlaybackQueueChange> {
    let events = playback_events(messages).into_iter();
    let changes = events.filter_map(|event| match event {
        PlaybackEvent::PlaybackQueueChanged { media, change, .. } if *media == of => Some(change),
        _ => None,
    });
    changes.cloned().collect()
}

/// The queue of this kind for whoever was told all this since they arrived.
fn followed(messages: &[ServerMessage], of: PlaybackMedia) -> PlaybackQueue {
    let changes = changes(messages, of).into_iter();
    changes.fold(PlaybackQueue::default(), PlaybackQueue::changed)
}

fn moved(entry_id: PlaybackEntryId, before: Option<PlaybackEntryId>) -> PlaybackRequest {
    PlaybackRequest::MovePlaybackEntry { entry_id, before }
}

/// Alice launches this whole playlist in "salon".
async fn whole_playlist(
    (bench, program): (&Bench, &mut Program),
    alice: &mut Session,
    media: PlaybackMedia,
    listed: Vec<ListedVideo>,
) -> music_common::Queued {
    let id = accepted(alice, start(bench.channel("général"), media, playlist())).await;
    let request_id = program.asked_list().await;
    let total = u32::try_from(listed.len()).unwrap();
    for part in parts(request_id, listed, total) {
        program.send(&part).await;
    }
    queued(alice, id).await
}

/// Both queues of "salon", where three entries wait in each: their numbers.
async fn six_waiting(
    (bench, program): (&mut Bench, &mut Program),
    alice: &mut Session,
    salon: ChannelId,
) -> [Vec<PlaybackEntryId>; 2] {
    for media in [Music, Video] {
        for title in ["un", "deux", "trois", "quatre"] {
            let launched = launched(bench, program, alice, (media, title)).await;
            launched.unwrap();
        }
    }
    let shown = bench.both(salon).await;
    shown.map(|shown| shown.waiting.iter().map(|entry| entry.entry_id).collect())
}

/// F562: an admin, from outside, changes the order: everyone inside is told by
/// a single message; a member changes nothing, not even their own entries.
#[tokio::test]
async fn an_admin_changes_the_order_for_everyone() {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let [music, waiting] = six_waiting((&mut bench, &mut program), &mut alice, salon).await;
    bench.told(&mut bob).await;

    let to_the_top = moved(waiting[2], Some(waiting[0]));
    for member in [&mut alice, &mut bob] {
        let refused = ask(member, to_the_top.clone()).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden));
    }
    assert_eq!(changes(&bench.told(&mut bob).await, Video), []);

    ask(&mut bench.root, to_the_top).await.unwrap();
    let told = bench.told(&mut bob).await;
    let (entry_id, before) = (waiting[2], Some(waiting[0]));
    let change = PlaybackQueueChange::Moved { entry_id, before };
    assert_eq!(changes(&told, Video), [change]);
    assert_eq!(changes(&told, Music), []);
    let [_, shown] = bench.both(salon).await;
    assert_eq!(shown.titles(), ["un", "quatre", "deux", "trois"]);

    // Next to an entry of the other queue: nothing, for anyone.
    for request in [
        moved(waiting[2], Some(music[1])),
        moved(music[1], Some(waiting[0])),
    ] {
        assert_eq!(ask(&mut bench.root, request).await, Ok(()));
    }
    let told = bench.told(&mut bob).await;
    assert_eq!(
        (changes(&told, Music), changes(&told, Video)),
        Default::default()
    );
    bench.server.shutdown().await;
}

/// F519: a long queue is told once, on arrival; then what changes only.
#[tokio::test]
async fn a_long_queue_is_not_told_again() {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    bench.told(&mut bob).await;
    let hundred = videos(&[Some(60); 100]);
    let added = whole_playlist((&bench, &mut program), &mut alice, Music, hundred).await;
    assert_eq!(added, Ok((0, 100, 100)));
    let told = bench.told(&mut bob).await;
    let sizes: Vec<_> = changes(&told, Music).iter().map(size).collect();
    // A queue that starts, then two pages.
    assert_eq!(sizes, [0, 50, 49]);

    let mut carol = bench.seated("carol", salon).await;
    let arrival = bench.told(&mut carol).await;
    let sizes: Vec<_> = changes(&arrival, Music).iter().map(size).collect();
    assert_eq!(sizes, [50, 49]);
    let same = followed(&told, Music);
    assert_eq!(followed(&arrival, Music), same);

    let entry_id = same.as_slice()[70].entry_id;
    let clear = PlaybackRequest::ControlPlayback {
        entry_id,
        action: PlaybackAction::Remove,
    };
    ask(&mut alice, clear).await.unwrap();
    for member in [&mut bob, &mut carol] {
        let told = changes(&bench.told(member).await, Music);
        assert!(
            matches!(&told[..], [PlaybackQueueChange::Removed { entry_ids }]
                if entry_ids.as_slice() == [entry_id]),
            "{told:?}"
        );
    }
    bench.server.shutdown().await;
}

/// Entries that a difference carries.
fn size(change: &PlaybackQueueChange) -> usize {
    match change {
        PlaybackQueueChange::Replaced { entries } | PlaybackQueueChange::Added { entries } => {
            entries.as_slice().len()
        }
        PlaybackQueueChange::Removed { entry_ids } => entry_ids.as_slice().len(),
        PlaybackQueueChange::Moved { .. } => 1,
        PlaybackQueueChange::Unknown => 0,
    }
}

/// F519: members arrive while a playlist is being added, one after the other:
/// all of them end up with the queue of the server, whole.
#[tokio::test]
async fn those_who_arrive_during_an_addition_miss_nothing() {
    let (mut bench, mut program) = connected().await;
    let (salon, general) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut newcomers = Vec::new();
    for rank in 0..6 {
        newcomers.push(bench.member(&format!("membre{rank}")).await);
    }
    let id = accepted(&mut alice, start(general, Music, playlist())).await;
    let request_id = program.asked_list().await;
    let answer = parts(request_id, videos(&[Some(60); 200]), 200);
    let arrivals = async {
        for member in &mut newcomers {
            join(member, salon).await.unwrap();
        }
    };
    let additions = async {
        for part in &answer {
            program.send(part).await;
        }
        queued(&mut alice, id).await
    };
    let ((), added) = tokio::join!(arrivals, additions);
    assert_eq!(added, Ok((0, 100, 200)));
    let expected = bench.music(salon).await;
    assert_eq!(expected.waiting.len(), 99);
    for mut member in newcomers {
        // `join` read nothing past its answer: the queue comes after it.
        let known = followed(&bench.told(&mut member).await, Music);
        assert_eq!(known.as_slice(), expected.waiting);
    }
    bench.server.shutdown().await;
}

/// F519: 200 videos with the longest titles go through both connections: the
/// parts of the program, then the queue, that two members fill.
#[tokio::test]
async fn the_longest_titles_go_through_both_connections() {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let title = "😀".repeat(MAX_PREVIEW_TITLE_CHARS);
    let longest = || {
        let mut videos = videos(&[Some(60); 200]);
        videos
            .iter_mut()
            .for_each(|video| video.title = text(&title));
        videos
    };
    for (member, place) in [(&mut alice, 0), (&mut bob, 100)] {
        let added = whole_playlist((&bench, &mut program), member, Music, longest()).await;
        assert_eq!(added, Ok((place, 100, 200)));
    }
    let mut carol = bench.seated("carol", salon).await;
    let known = followed(&bench.told(&mut carol).await, Music);
    assert_eq!(known.as_slice().len(), 199);
    let mut titles = known.as_slice().iter().map(|entry| entry.title.as_str());
    assert!(titles.all(|shown| shown == title));
    program.alive().await;
    bench.server.shutdown().await;
}

/// F519: a playlist whose end never comes adds nothing, whether the program
/// says so or says no more; its late end is ignored.
#[tokio::test]
async fn half_a_playlist_adds_nothing() {
    let (mut bench, mut program) = connected().await;
    let (salon, general) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let answer = |request_id| parts(request_id, videos(&[Some(60); 80]), 80);

    let id = accepted(&mut alice, start(general, Music, playlist())).await;
    let request_id = program.asked_list().await;
    program.send(&answer(request_id)[0]).await;
    let failure = failed(request_id, CompanionFailure::YoutubeUnavailable);
    program.send(&failure).await;
    let refused = Err(PlaybackFailure::YoutubeUnavailable);
    assert_eq!(queued(&mut alice, id).await, refused);

    let id = accepted(&mut alice, start(general, Music, playlist())).await;
    let request_id = program.asked_list().await;
    let late = answer(request_id);
    program.send(&late[0]).await;
    program.alive().await;
    pass(&mut bench, &mut program, 65).await;
    assert_eq!(queued(&mut alice, id).await, refused);
    program.send(&late[1]).await;
    program.alive().await;
    assert_eq!(bench.music(salon).await.current, None);
    bench.server.shutdown().await;
}
