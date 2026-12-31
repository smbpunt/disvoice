//! Who is told what of the music and the videos (F543), against a real
//! server: the title to those who see the voice channel, the queue
//! to those inside and to the admins, nothing to the others.

mod common;
mod files_common;
mod play_common;
mod raw_common;
mod youtube_common;

use PlaybackMedia::{Music, Video};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, ErrorCode, PlaybackAction, PlaybackEvent,
    PlaybackMedia, PlaybackPage, PlaybackQueue, PlaybackQueueChange, PlaybackRequest,
    PlaybackState, ServerMessage, ServerSnapshot,
};
use play_common::{Bench, ask, control, join, leave, playback_events, plays, watch};

/// Channels whose current video, and whose queue of videos, were told: nobody
/// plays music here, and what is said of it is left aside.
fn told_channels(messages: &[ServerMessage]) -> (Vec<ChannelId>, Vec<ChannelId>) {
    let (mut current, mut queues) = (Vec::new(), Vec::new());
    for event in playback_events(messages) {
        match event {
            PlaybackEvent::PlaybackChanged { media: Music, .. }
            | PlaybackEvent::PlaybackQueueChanged { media: Music, .. } => {}
            PlaybackEvent::PlaybackChanged { channel_id, .. } => current.push(*channel_id),
            PlaybackEvent::PlaybackQueueChanged { channel_id, .. } => queues.push(*channel_id),
            other => panic!("unexpected {other:?}"),
        }
    }
    (current, queues)
}

/// Channels that play in this state.
fn playing(state: &ServerSnapshot) -> Vec<ChannelId> {
    state.playbacks.iter().map(|one| one.channel_id).collect()
}

/// A member who does not see a voice channel is told nothing of it, neither
/// live nor in `welcome`; an admin in the same place is.
#[tokio::test]
async fn an_invisible_channel_tells_nothing() {
    let mut bench = Bench::start().await;
    let hidden = bench.channel("coulisses");
    let mut bob = bench.member("bob").await;
    let mut root = bench.member("chef").await;
    let user_id = root.user_id;
    let role = Role::Admin;
    let promotion = common::roles::set_role(user_id, role);
    bench.root.ask(promotion).await.0.unwrap();
    join(&mut root, hidden).await.unwrap();
    let entry = bench.play(&mut root, hidden, ("secret", 600)).await;
    bench.launch(&mut root, "autre secret").await.unwrap();
    control(&mut root, entry, PlaybackAction::Skip)
        .await
        .unwrap();

    let told = bench.told(&mut bob).await;
    assert_eq!(playback_events(&told), Vec::<&PlaybackEvent>::new());
    let fetch = PlaybackRequest::FetchPlayback { channel_id: hidden };
    assert_eq!(ask(&mut bob, fetch).await, Err(ErrorCode::Forbidden));
    let newcomer = bench.member("dave").await;
    assert_eq!(playing(&newcomer.server), []);
    assert_eq!(bench.state(hidden).await.titles(), ["autre secret"]);
    bench.server.shutdown().await;
}

/// F543: outside a channel they see, a member is told what plays, not what
/// waits; inside, all of it.
#[tokio::test]
async fn the_queue_is_told_inside_only() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.member("bob").await;
    bench.told(&mut alice).await;
    let mut told = Vec::new();
    for title in ["un", "deux"] {
        let (launched, meanwhile) = bench.launch_told(&mut alice, title).await;
        launched.unwrap();
        told.extend(meanwhile);
    }
    // What plays, then the number of its note (F539).
    bench.noted(salon).await;
    told.extend(bench.told(&mut alice).await);
    let (current, queues) = told_channels(&told);
    assert_eq!((current, queues), (vec![salon; 2], vec![salon, salon]));
    let (current, queues) = told_channels(&bench.told(&mut bob).await);
    assert_eq!((current, queues), (vec![salon; 2], vec![]));

    // A newcomer learns what plays from `welcome`; the queue on arrival.
    let mut dave = bench.member("dave").await;
    assert_eq!(playing(&dave.server), [salon]);
    let entry = &dave.server.playbacks[0].current.entry;
    assert_eq!(entry.title.as_str(), "un");
    assert_eq!(entry.requester.nickname.as_str(), "alice");
    let frame = serde_json::to_string(&dave.server.playbacks).unwrap();
    assert!(!frame.contains("text_channel"), "{frame}");
    join(&mut dave, salon).await.unwrap();
    let told = bench.told(&mut dave).await;
    let events = playback_events(&told);
    let [
        PlaybackEvent::PlaybackChanged {
            media: Music,
            current: None,
            ..
        },
        PlaybackEvent::PlaybackChanged {
            media: Video,
            current: Some(current),
            ..
        },
        PlaybackEvent::PlaybackQueueChanged {
            media: Music,
            change: no_music,
            ..
        },
        PlaybackEvent::PlaybackQueueChanged {
            media: Video,
            change: videos,
            ..
        },
    ] = events[..]
    else {
        panic!("both states, then both queues: {events:?}")
    };
    assert_eq!(current.entry.title.as_str(), "un");
    assert_eq!(*no_music, empty());
    let videos = PlaybackQueue::default().changed(videos.clone());
    assert_eq!(videos.as_slice()[0].title.as_str(), "deux");
    // Once out, the queue is no longer theirs.
    leave(&mut dave).await;
    bench.launch(&mut alice, "trois").await.unwrap();
    let (current, queues) = told_channels(&bench.told(&mut dave).await);
    assert_eq!((current, queues), (vec![], vec![]));
    bench.server.shutdown().await;
}

/// A queue where nothing waits.
fn empty() -> PlaybackQueueChange {
    PlaybackQueueChange::Replaced {
        entries: PlaybackPage::default(),
    }
}

/// On arrival, both are told even if nothing plays: what the client held of a
/// former visit is replaced.
#[tokio::test]
async fn an_arrival_is_told_that_nothing_plays() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let told = bench.told(&mut alice).await;
    let events = playback_events(&told);
    let [
        PlaybackEvent::PlaybackChanged {
            media: Music,
            current: None,
            ..
        },
        PlaybackEvent::PlaybackChanged {
            media: Video,
            current: None,
            ..
        },
        PlaybackEvent::PlaybackQueueChanged {
            media: Music,
            change: music,
            ..
        },
        PlaybackEvent::PlaybackQueueChanged {
            media: Video,
            change: videos,
            ..
        },
    ] = events[..]
    else {
        panic!("both states, then both queues: {events:?}")
    };
    assert_eq!((music, videos), (&empty(), &empty()));
    bench.server.shutdown().await;
}

/// F110, F543: moved into a reserved channel by an admin, a guest is told
/// what plays there, watches it, and loses sight of it when they leave.
#[tokio::test]
async fn a_guest_of_a_reserved_channel_is_told_what_plays() {
    let mut bench = Bench::start().await;
    let (salon, hidden) = (bench.channel("salon"), bench.channel("coulisses"));
    let mut boss = bench.member("chef").await;
    let user_id = boss.user_id;
    let role = Role::Admin;
    let promotion = common::roles::set_role(user_id, role);
    bench.root.ask(promotion).await.0.unwrap();
    join(&mut boss, hidden).await.unwrap();
    let entry = bench.play(&mut boss, hidden, ("secret", 600)).await;
    bench.launch(&mut boss, "ensuite").await.unwrap();
    let mut alice = bench.seated("alice", salon).await;
    bench.told(&mut alice).await;
    let request = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: hidden,
    };
    bench.root.ask(request).await.0.unwrap();
    bench.advance(30).await;
    let told = bench.told(&mut alice).await;
    let (current, queues) = told_channels(&told);
    assert!(current.contains(&hidden), "{told:?}");
    assert_eq!(queues, [hidden]);
    watch(&mut alice, entry).await.unwrap();
    plays(&mut alice, entry, 600, 30).await.unwrap();
    assert_eq!(bench.state(hidden).await.at(), (PlaybackState::Playing, 30));

    leave(&mut alice).await;
    control(&mut boss, entry, PlaybackAction::Skip)
        .await
        .unwrap();
    let told = bench.told(&mut alice).await;
    let (current, queues) = told_channels(&told);
    assert!(
        !current.contains(&hidden) && !queues.contains(&hidden),
        "{told:?}"
    );
    bench.server.shutdown().await;
}

/// F74, F543: a channel that opens to everyone, or a promotion, brings what
/// plays with the refreshed state, then as it is at that moment.
#[tokio::test]
async fn a_refreshed_state_holds_what_plays() {
    let mut bench = Bench::start().await;
    let hidden = bench.channel("coulisses");
    let mut boss = bench.member("chef").await;
    let mut bob = bench.member("bob").await;
    let user_id = boss.user_id;
    let role = Role::Admin;
    let promotion = common::roles::set_role(user_id, role);
    bench.root.ask(promotion).await.0.unwrap();
    join(&mut boss, hidden).await.unwrap();
    bench.play(&mut boss, hidden, ("secret", 600)).await;
    bench.advance(20).await;
    let request = ClientMessage::SetChannelAudience {
        channel_id: hidden,
        audience: ChannelAudience::Everyone,
    };
    bench.root.ask(request).await.0.unwrap();
    let told = bench.told(&mut bob).await;
    let refreshed = told.iter().rev().find_map(|message| match message {
        ServerMessage::ViewRefreshed { server } => Some(server),
        _ => None,
    });
    let state = refreshed.expect("view_refreshed");
    assert_eq!(playing(state), [hidden]);
    let clock = state.playbacks[0].current.clock;
    assert_eq!(clock.state, PlaybackState::Playing);
    assert_eq!(clock.position_ms.get(), 20_000);
    let (current, queues) = told_channels(&told);
    assert_eq!((current, queues), (vec![hidden], vec![]));
    bench.server.shutdown().await;
}
