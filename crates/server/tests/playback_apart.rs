//! A music and a video at the same time in a voice channel, against a real
//! server and its music program: neither knows of the other (F521, F524,
//! F525).

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::PlaybackMedia::{Music, Video};
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, PlaybackAction, PlaybackEvent, PlaybackMedia,
    PlaybackReport, PlaybackRequest, PlaybackSpeed, PlaybackState, ServerMessage,
};
use files_common::Session;
use music_common::{Program, connected, launched, pass};
use play_common::{
    Bench, Shown, ask, at, control, join, leave, playback_events, plays, report, watch,
};

const TITLES: [&str; 3] = ["un", "deux", "trois"];

/// Alice, in "salon", launched three pieces of music and three videos, and
/// watches the first one, which plays. The music waits for its sound (T222):
/// paused, it is never given up.
async fn both_play() -> (Bench, Program, Session) {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for title in TITLES {
        for media in [Music, Video] {
            let queued = launched(&bench, &mut program, &mut alice, (media, title)).await;
            queued.unwrap();
        }
    }
    bench.noted(salon).await;
    let [music, videos] = bench.both(salon).await;
    let position_ms = at(3);
    let pause = PlaybackAction::Pause { position_ms };
    control(&mut alice, music.id(), pause).await.unwrap();
    watch(&mut alice, videos.id()).await.unwrap();
    plays(&mut alice, videos.id(), 600, 0).await.unwrap();
    (bench, program, alice)
}

/// Both queues, the one of this kind first.
async fn read(bench: &mut Bench, media: PlaybackMedia) -> (Shown, Shown) {
    let salon = bench.channel("salon");
    let [music, videos] = bench.both(salon).await;
    match media {
        Music => (music, videos),
        Video => (videos, music),
    }
}

/// Kinds that these messages are about.
fn kinds(messages: &[ServerMessage]) -> Vec<PlaybackMedia> {
    let kinds = playback_events(messages).into_iter().map(|event| {
        let (PlaybackEvent::PlaybackChanged { media, .. }
        | PlaybackEvent::PlaybackQueueChanged { media, .. }) = event
        else {
            panic!("{event:?}")
        };
        *media
    });
    kinds.collect()
}

/// What is asked of one of the two, by whom, and what is left of it.
struct Act {
    by_admin: bool,
    request: PlaybackRequest,
    left: &'static [&'static str],
}

/// Every request on a queue, one after the other.
fn acts(channel_id: ChannelId, media: PlaybackMedia, shown: &Shown) -> Vec<Act> {
    let on = |entry_id, action| PlaybackRequest::ControlPlayback { entry_id, action };
    let act = |request, left| Act {
        by_admin: false,
        request,
        left,
    };
    let current = shown.id();
    let (playing, moved) = (at(3), at(40));
    let mut acts = vec![
        act(
            on(
                current,
                PlaybackAction::Pause {
                    position_ms: playing,
                },
            ),
            &TITLES[..],
        ),
        act(
            on(current, PlaybackAction::Seek { position_ms: moved }),
            &TITLES[..],
        ),
        act(
            on(current, PlaybackAction::Resume { position_ms: moved }),
            &TITLES[..],
        ),
        act(
            on(shown.waiting[1].entry_id, PlaybackAction::Remove),
            &["un", "deux"],
        ),
        act(on(current, PlaybackAction::Skip), &["deux"]),
        Act {
            by_admin: true,
            request: PlaybackRequest::StopPlayback { channel_id, media },
            left: &[],
        },
    ];
    match media {
        Music => {}
        Video => {
            let speed = PlaybackSpeed::Double;
            acts.insert(
                0,
                act(on(current, PlaybackAction::SetSpeed { speed }), &TITLES),
            );
        }
    }
    acts
}

/// F521, F523, F524: whatever is asked of one, the other stays where it is,
/// and nobody is told anything of it.
#[tokio::test]
async fn what_is_asked_of_one_does_not_touch_the_other() {
    for media in [Music, Video] {
        let (mut bench, _program, mut alice) = both_play().await;
        let salon = bench.channel("salon");
        let (shown, other) = read(&mut bench, media).await;
        bench.told(&mut alice).await;
        for act in acts(salon, media, &shown) {
            let session = match act.by_admin {
                true => &mut bench.root,
                false => &mut alice,
            };
            let name = format!("{:?}", act.request);
            assert_eq!(ask(session, act.request).await, Ok(()), "{name}");
            let (mine, untouched) = read(&mut bench, media).await;
            assert_eq!(mine.titles(), act.left, "{name}");
            assert_eq!(untouched, other, "{name}");
        }
        let told = kinds(&bench.told(&mut alice).await);
        assert!(!told.is_empty());
        assert!(told.iter().all(|kind| *kind == media), "{told:?}");
        bench.server.shutdown().await;
    }
}

/// F524: `clear` empties one queue; what plays and the other queue go on.
#[tokio::test]
async fn clearing_one_queue_leaves_the_other() {
    for media in [Music, Video] {
        let (mut bench, _program, mut alice) = both_play().await;
        let channel_id = bench.channel("salon");
        let (_, other) = read(&mut bench, media).await;
        let clear = PlaybackRequest::ClearPlaybackQueue { channel_id, media };
        ask(&mut alice, clear).await.unwrap();
        let (mine, untouched) = read(&mut bench, media).await;
        assert_eq!(mine.titles(), ["un"]);
        assert_eq!(untouched, other);
        bench.server.shutdown().await;
    }
}

/// F521, F536: a video that ends, then one that YouTube refuses, leave the
/// music; a piece of music given up leaves the video, which goes on.
#[tokio::test]
async fn an_end_or_a_failure_stays_on_its_side() {
    let (mut bench, mut program, mut alice) = both_play().await;
    let (videos, music) = read(&mut bench, Video).await;
    pass(&mut bench, &mut program, 600).await;
    let (after, untouched) = read(&mut bench, Video).await;
    assert_eq!(after.titles(), ["deux", "trois"]);
    assert_ne!(after.id(), videos.id());
    assert_eq!(untouched, music);
    let entry = after.id();
    watch(&mut alice, entry).await.unwrap();
    report(&mut alice, entry, PlaybackReport::Blocked)
        .await
        .unwrap();
    let (after, untouched) = read(&mut bench, Video).await;
    assert_eq!(after.titles(), ["trois"]);
    assert_eq!(untouched, music);

    let entry = after.id();
    watch(&mut alice, entry).await.unwrap();
    plays(&mut alice, entry, 600, 0).await.unwrap();
    let position_ms = at(3);
    let resume = PlaybackAction::Resume { position_ms };
    control(&mut alice, music.id(), resume).await.unwrap();
    pass(&mut bench, &mut program, 30).await;
    let (music, video) = read(&mut bench, Music).await;
    assert_eq!(music.titles(), ["deux", "trois"]);
    assert_eq!(
        (video.id(), video.at()),
        (entry, (PlaybackState::Playing, 30))
    );
    bench.server.shutdown().await;
}

/// F525: an empty channel keeps both for thirty seconds, the same for the two;
/// who comes back in time finds them, later, neither.
#[tokio::test]
async fn an_empty_channel_keeps_both_for_a_return() {
    let (mut bench, mut program, mut alice) = both_play().await;
    let salon = bench.channel("salon");
    let (music, videos) = read(&mut bench, Music).await;
    let position_ms = at(3);
    let resume = PlaybackAction::Resume { position_ms };
    control(&mut alice, music.id(), resume).await.unwrap();
    pass(&mut bench, &mut program, 10).await;
    leave(&mut alice).await;
    pass(&mut bench, &mut program, 29).await;
    let waiting = |seconds| (PlaybackState::Waiting, seconds);
    let (left_music, left_videos) = read(&mut bench, Music).await;
    assert_eq!(
        (left_music.at(), left_videos.at()),
        (waiting(3), waiting(10))
    );

    join(&mut alice, salon).await.unwrap();
    let (found_music, found_videos) = read(&mut bench, Music).await;
    assert_eq!(found_music.at(), (PlaybackState::Loading, 3), "it goes on");
    assert_eq!(found_videos.at(), waiting(10), "for a player");
    assert_eq!(
        (found_music.id(), found_videos.id()),
        (music.id(), videos.id())
    );
    assert_eq!(found_music.titles(), TITLES);
    assert_eq!(found_videos.titles(), TITLES);

    leave(&mut alice).await;
    pass(&mut bench, &mut program, 30).await;
    let gone = read(&mut bench, Music).await;
    assert_eq!(gone, (Shown::default(), Shown::default()));
    bench.server.shutdown().await;
}

/// F74, F521: a refreshed view carries both; one that stopped just before is
/// not in it, the other is.
#[tokio::test]
async fn a_refreshed_view_holds_what_is_left() {
    let (mut bench, _program, _alice) = both_play().await;
    let channel_id = bench.channel("salon");
    let mut bob = bench.member("bob").await;
    let mut expected = vec![Music, Video];
    for stopped in [None, Some(Music), Some(Video)] {
        if let Some(media) = stopped {
            let stop = PlaybackRequest::StopPlayback { channel_id, media };
            ask(&mut bench.root, stop).await.unwrap();
            expected.retain(|one| *one != media);
        }
        bench.told(&mut bob).await;
        for audience in [ChannelAudience::Admins, ChannelAudience::Everyone] {
            // Any channel that opens refreshes the view of bob.
            let channel_id = bench.channel("jeu");
            let request = ClientMessage::SetChannelAudience {
                channel_id,
                audience,
            };
            bench.root.ask(request).await.0.unwrap();
        }
        let told = bench.told(&mut bob).await;
        let refreshed = told.iter().position(|one| {
            matches!(one, ServerMessage::ViewRefreshed { server }
                if server.playbacks.iter().map(|one| one.media).eq(expected.clone()))
        });
        let refreshed = refreshed.unwrap_or_else(|| panic!("{expected:?}: {told:?}"));
        assert_eq!(kinds(&told[refreshed..]), expected);
    }
    bench.server.shutdown().await;
}
