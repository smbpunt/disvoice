//! Playlists (F519): what the program lists, what is left out, what the queue
//! takes, and in which order.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::PlaybackFailure::{self, NotFound, TooLong};
use disvoice_protocol::PlaybackMedia;
use disvoice_protocol::companion::{CompanionFailure, FromCompanion, ToCompanion};
use music_common::{
    accepted, connected, failed, lasts, launched, music, pass, playlist, queued, start,
};

const HOUR: u64 = 3600;

/// F519, F547: told the playlist alone; private, deleted and too long videos
/// are left out, and counted in the length of the whole.
#[tokio::test]
async fn a_playlist_adds_what_can_be_launched() {
    for (media, kept) in [
        (PlaybackMedia::Music, vec!["Titre 1", "Titre 4"]),
        (PlaybackMedia::Video, vec!["Titre 1", "Titre 3", "Titre 4"]),
    ] {
        let (mut bench, mut program) = connected().await;
        let (salon, text) = (bench.channel("salon"), bench.channel("général"));
        let mut alice = bench.seated("alice", salon).await;
        let id = accepted(&mut alice, start(text, media, playlist())).await;
        let durations = [Some(60), None, Some(7 * HOUR), Some(6 * HOUR), None];
        program.list(&durations, 80).await;
        let added = kept.len() as u64;
        assert_eq!(queued(&mut alice, id).await, Ok((0, added, 80)));
        let shown = match media {
            PlaybackMedia::Music => bench.music(salon).await,
            PlaybackMedia::Video => bench.state(salon).await,
        };
        assert_eq!(shown.titles(), kept);
        let entry = &shown.current.as_ref().unwrap().entry;
        assert_eq!(entry.duration_ms, Some(lasts(60)));
        // Neither the titles nor anything else is asked of YouTube.
        assert_eq!(bench.youtube.paths(), Vec::<String>::new());
        bench.server.shutdown().await;
    }
}

/// F519: nothing to launch says why.
#[tokio::test]
async fn a_playlist_without_anything_to_launch_is_refused() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let request = || start(text, PlaybackMedia::Music, playlist());
    for (durations, reason) in [
        (vec![], NotFound),
        (vec![None, None], NotFound),
        (vec![None, Some(7 * HOUR)], TooLong),
    ] {
        let id = accepted(&mut alice, request()).await;
        program.list(&durations, 2).await;
        assert_eq!(queued(&mut alice, id).await, Err(reason), "{durations:?}");
    }
    let id = accepted(&mut alice, request()).await;
    program.next().await;
    let number = disvoice_protocol::RequestId(4);
    program
        .send(&failed(number, CompanionFailure::NotFound))
        .await;
    assert_eq!(queued(&mut alice, id).await, Err(NotFound));
    assert_eq!(bench.music(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F519: the share of a member, then the whole queue, stop a playlist on the
/// way: what was added stays, and a full queue takes nothing.
#[tokio::test]
async fn a_playlist_fills_the_queue_up_to_its_bounds() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut carol = bench.seated("carol", salon).await;
    let request = || start(text, PlaybackMedia::Music, playlist());

    let id = accepted(&mut carol, music(text, "aaaaaaaaaaa")).await;
    program.describe("Une chanson", 60).await;
    assert_eq!(queued(&mut carol, id).await, Ok((0, 1, 1)));
    let id = accepted(&mut alice, request()).await;
    program.list(&[Some(60); 50], 200).await;
    assert_eq!(queued(&mut alice, id).await, Ok((1, 25, 200)));
    let id = accepted(&mut alice, request()).await;
    program.list(&[Some(60)], 1).await;
    let full = Err(PlaybackFailure::QueueFull);
    assert_eq!(queued(&mut alice, id).await, full);
    for (place, added) in (26..).step_by(25).zip([25, 25, 25, 25, 25, 25, 24]) {
        let mut other = bench.seated(&format!("membre{place}"), salon).await;
        let id = accepted(&mut other, request()).await;
        program.list(&[Some(60); 50], 50).await;
        assert_eq!(queued(&mut other, id).await, Ok((place, added, 50)));
    }
    let id = accepted(&mut carol, request()).await;
    program.list(&[Some(60); 50], 50).await;
    assert_eq!(queued(&mut carol, id).await, full);
    assert_eq!(bench.music(salon).await.titles().len(), 200);
    bench.server.shutdown().await;
}

/// F519: in a queue, what was asked for first goes first, however long its
/// answer takes.
#[tokio::test]
async fn a_slow_playlist_keeps_its_turn() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let slow = accepted(&mut alice, start(text, PlaybackMedia::Music, playlist())).await;
    let list = program.next_text().await.unwrap();
    assert_eq!(
        list,
        r#"{"type":"list","request_id":1,"playlist_id":"PLune-liste","limit":50}"#
    );
    let quick = accepted(&mut bob, music(text, "aaaaaaaaaaa")).await;
    program.describe("Une chanson", 60).await;
    program.alive().await;
    assert_eq!(bench.music(salon).await.current, None);
    let videos = music_common::listed(&[Some(60), Some(60)]);
    program
        .send(&FromCompanion::Listed {
            request_id: disvoice_protocol::RequestId(1),
            title: None,
            videos,
            total: 2,
            last: true,
        })
        .await;
    assert_eq!(queued(&mut alice, slow).await, Ok((0, 2, 2)));
    assert_eq!(queued(&mut bob, quick).await, Ok((2, 1, 1)));
    let shown = bench.music(salon).await;
    assert_eq!(shown.titles(), ["Titre 1", "Titre 2", "Une chanson"]);
    bench.server.shutdown().await;
}

/// F521: a slow playlist of music delays no video, nor the other way round:
/// only the launches of its own queue wait for it.
#[tokio::test]
async fn a_slow_playlist_does_not_hold_the_other_kind() {
    for slow in PlaybackMedia::ALL {
        let quick = match slow {
            PlaybackMedia::Music => PlaybackMedia::Video,
            PlaybackMedia::Video => PlaybackMedia::Music,
        };
        let (mut bench, mut program) = connected().await;
        let (salon, text) = (bench.channel("salon"), bench.channel("général"));
        let mut alice = bench.seated("alice", salon).await;
        let mut bob = bench.seated("bob", salon).await;
        let asked = accepted(&mut alice, start(text, slow, playlist())).await;
        let ToCompanion::List { request_id, .. } = program.next().await else {
            panic!("list expected");
        };
        // No time passes: the turn of the playlist is still its own.
        for (place, title) in ["Une", "Deux"].into_iter().enumerate() {
            let queued = launched(&bench, &mut program, &mut bob, (quick, title)).await;
            assert_eq!(queued, Ok((place as u64, 1, 1)), "{slow:?} is slow");
        }
        let [music, videos] = bench.both(salon).await;
        let (waited, launched) = match slow {
            PlaybackMedia::Music => (music, videos),
            PlaybackMedia::Video => (videos, music),
        };
        assert_eq!(launched.titles(), ["Une", "Deux"]);
        assert_eq!(waited.current, None);
        let listed = FromCompanion::Listed {
            request_id,
            title: None,
            videos: music_common::listed(&[Some(60), Some(60)]),
            total: 2,
            last: true,
        };
        program.send(&listed).await;
        assert_eq!(queued(&mut alice, asked).await, Ok((0, 2, 2)));
        bench.server.shutdown().await;
    }
}

/// F545: a program stuck on a playlist does not hold back what the others
/// launch: fifteen seconds, then they go first.
#[tokio::test]
async fn a_stuck_playlist_loses_its_turn() {
    let (mut bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let stuck = start(text, PlaybackMedia::Music, playlist());
    let stuck = accepted(&mut alice, stuck).await;
    let ToCompanion::List { request_id, .. } = program.next().await else {
        panic!("list expected");
    };
    let quick = accepted(&mut bob, music(text, "aaaaaaaaaaa")).await;
    program.describe("Une chanson", 60).await;
    program.alive().await;
    pass(&mut bench, &mut program, 14).await;
    assert_eq!(bench.music(salon).await.current, None);
    pass(&mut bench, &mut program, 1).await;
    assert_eq!(queued(&mut bob, quick).await, Ok((0, 1, 1)));
    let videos = music_common::listed(&[Some(60)]);
    let listed = FromCompanion::Listed {
        request_id,
        title: None,
        videos,
        total: 1,
        last: true,
    };
    program.send(&listed).await;
    assert_eq!(queued(&mut alice, stuck).await, Ok((1, 1, 1)));
    bench.server.shutdown().await;
}
