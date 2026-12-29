//! A video launched by its link, against a real server and a fake YouTube
//! (F515, F516, F519, F546): what reaches YouTube, every refusal before the
//! `ack`, the rate, and what needs the music program.

mod common;
mod direct_common;
mod files_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use direct_common::direct_with;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, MAX_PREVIEW_TITLE_CHARS, MessageId, PlaybackAction,
    PlaybackFailure, PlaybackMedia, PlaybackPolicy, PlaybackRequest, PlaybackSearch,
    PlaybackTarget, PlaylistId, ShareAudio, ShareSource,
};
use files_common::Session;
use play_common::{Bench, CHANNELS, Launched, Refused, control, join, launch, leave, video};
use playback_common::{KEY, OFF, ON, set_right, switch};
use youtube_common::{TITLE, oembed_path};

const FORBIDDEN: Launched = Err(Refused::Error(ErrorCode::Forbidden));
const INVALID: Launched = Err(Refused::Error(ErrorCode::InvalidState));
const NOT_FOUND: Launched = Err(Refused::Error(ErrorCode::NotFound));
const LIMITED: Launched = Err(Refused::Failed(PlaybackFailure::RateLimited));

/// Launches this target from this text channel.
async fn start(session: &mut Session, text: ChannelId, target: PlaybackTarget) -> Launched {
    launch(session, video(text, target)).await.0
}

/// A new video, whose oEmbed answers.
fn new_video(bench: &Bench) -> PlaybackTarget {
    let video_id = bench.youtube.video(TITLE);
    PlaybackTarget::Video { video_id }
}

/// F515, F519: acknowledged, then its place; its title comes from the oEmbed,
/// asked once, at an address written by the server.
#[tokio::test]
async fn a_video_is_launched_by_its_identifier() {
    let mut bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut asked = Vec::new();
    for (place, title) in ["Première", "Deuxième"].into_iter().enumerate() {
        let video_id = bench.youtube.video(title);
        asked.push(oembed_path(&video_id));
        let target = PlaybackTarget::Video { video_id };
        assert_eq!(start(&mut alice, text, target).await, Ok(place as u64));
    }
    let shown = bench.state(salon).await;
    assert_eq!(shown.titles(), ["Première", "Deuxième"]);
    let entry = shown.current.unwrap().entry;
    assert_eq!(entry.requester.user_id, alice.user_id);
    assert_eq!(entry.duration_ms, None);
    assert_eq!(bench.youtube.paths(), asked);
    let requests = bench.youtube.world.site.requests();
    assert_eq!(requests[0].header("host"), Some(youtube_common::HOST));
    bench.server.shutdown().await;
}

/// F416, F515: a hostile title is cleaned and bounded, never interpreted.
#[tokio::test]
async fn a_hostile_title_is_cleaned() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let long = "é".repeat(MAX_PREVIEW_TITLE_CHARS * 3);
    let hostile = [
        "<b>@tous</b> \u{202e}\u{7}!play\n\n  autre\u{2028}ligne  ",
        "\"}]} ${jndi:x} %s 😀",
        &long,
    ];
    for title in hostile {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let shown = bench.state(salon).await;
    let titles = shown.titles();
    assert_eq!(titles[0], "<b>@tous</b> !play autre ligne");
    assert_eq!(titles[1], hostile[1]);
    assert!(titles[2].chars().count() <= MAX_PREVIEW_TITLE_CHARS);
    assert!(titles[2].starts_with("ééé"));
    bench.server.shutdown().await;
}

/// F516: out of voice, or from a place where one does not write, the refusal
/// comes instead of the `ack`; YouTube is asked nothing and nothing is added.
#[tokio::test]
async fn a_place_where_one_does_not_write_launches_nothing() {
    let text_channels =
        "[[channels]]\nname = \"réservé\"\ntype = \"text\"\naudience = \"admins\"\n";
    let mut bench = Bench::with_channels(&format!("{CHANNELS}{text_channels}")).await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let (hidden, backstage) = (bench.channel("réservé"), bench.channel("coulisses"));
    let mut alice = bench.member("alice").await;
    let mut bob = bench.member("bob").await;
    let eve = bench.member("eve").await;
    let target = new_video(&bench);
    let hers = direct_with(&mut alice, bob.user_id).await;
    let theirs = direct_with(&mut bob, eve.user_id).await;
    let nowhere = ChannelId::new(9_999).unwrap();

    assert_eq!(
        start(&mut alice, text, target.clone()).await,
        INVALID,
        "out of voice"
    );
    join(&mut alice, salon).await.unwrap();
    for (place, refused) in [
        (nowhere, NOT_FOUND),
        (hidden, NOT_FOUND),
        (hers, INVALID),
        (theirs, NOT_FOUND),
    ] {
        let got = start(&mut alice, place, target.clone()).await;
        assert_eq!(got, refused, "{place:?}");
    }
    let message = |id| PlaybackTarget::Message {
        message_id: MessageId::new(id).unwrap(),
    };
    assert_eq!(start(&mut alice, text, message(77)).await, NOT_FOUND);
    // A guest of a reserved channel hears it, without writing in its chat.
    let request = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: backstage,
    };
    bench.root.ask(request).await.0.unwrap();
    assert_eq!(
        start(&mut alice, backstage, target.clone()).await,
        FORBIDDEN
    );
    assert_eq!(bench.youtube.paths(), Vec::<String>::new());
    assert_eq!(bench.state(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F541, F542: the same without the right to launch, or switched off.
#[tokio::test]
async fn without_the_right_nothing_is_launched() {
    let mut bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let target = new_video(&bench);
    for (policy, admins) in [
        (PlaybackPolicy::Admins, false),
        (PlaybackPolicy::Nobody, true),
    ] {
        set_right(&mut bench.root, salon, policy).await.unwrap();
        assert_eq!(start(&mut alice, text, target.clone()).await, FORBIDDEN);
        if admins {
            join(&mut bench.root, salon).await.unwrap();
            let refused = start(&mut bench.root, text, target.clone()).await;
            assert_eq!(refused, FORBIDDEN, "an admin neither");
            leave(&mut bench.root).await;
        }
    }
    let everyone = PlaybackPolicy::Everyone;
    set_right(&mut bench.root, salon, everyone).await.unwrap();
    switch(&mut bench.root, OFF).await.unwrap();
    let text_search = PlaybackSearch::new("une chanson").unwrap();
    let search = PlaybackRequest::SearchPlayback { text: text_search };
    assert_eq!(start(&mut alice, text, target.clone()).await, INVALID);
    assert_eq!(launch(&mut alice, search).await.0, INVALID);

    assert_eq!(bench.youtube.paths(), Vec::<String>::new());
    assert_eq!(bench.state(salon).await.current, None);
    switch(&mut bench.root, ON).await.unwrap();
    assert_eq!(start(&mut alice, text, target).await, Ok(0));
    bench.server.shutdown().await;
}

/// F516: the chat of a voice channel is a place to launch from, that of
/// another voice channel too.
#[tokio::test]
async fn the_chat_of_a_voice_channel_launches_too() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    for (place, text) in [salon, jeu].into_iter().enumerate() {
        let target = new_video(&bench);
        assert_eq!(start(&mut alice, text, target).await, Ok(place as u64));
    }
    assert_eq!(bench.state(salon).await.titles().len(), 2);
    assert_eq!(bench.state(jeu).await.current, None);
    bench.server.shutdown().await;
}

/// F519: ten launches a minute for a member, all their sessions together, the
/// failed ones included; the eleventh asks YouTube nothing.
#[tokio::test]
async fn the_eleventh_launch_of_the_minute_waits() {
    let bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let client = common::Client::new();
    let address = bench.server.local_addr();
    let mut alice = Session::open(address, &client, "alice").await;
    join(&mut alice, salon).await.unwrap();
    let mut bob = bench.seated("bob", salon).await;
    let missing = common::fake_site::Route::status(404);
    let video_id = bench.youtube.answering(missing);
    let absent = PlaybackTarget::Video { video_id };
    let not_found = Err(Refused::Failed(PlaybackFailure::NotFound));
    assert_eq!(start(&mut alice, text, absent).await, not_found);
    bench.clock.advance_seconds(1);
    for place in 0..9 {
        let target = new_video(&bench);
        assert_eq!(start(&mut alice, text, target).await, Ok(place));
    }
    let asked = bench.youtube.paths().len();
    assert_eq!(asked, 10);
    let target = new_video(&bench);
    assert_eq!(start(&mut alice, text, target.clone()).await, LIMITED);
    // Another session of hers is no way around.
    let mut again = Session::open(address, &client, "alice").await;
    join(&mut again, salon).await.unwrap();
    assert_eq!(start(&mut again, text, target.clone()).await, LIMITED);
    assert_eq!(bench.youtube.paths().len(), asked);
    assert_eq!(start(&mut bob, text, new_video(&bench)).await, Ok(9));

    // A minute after the first one, a single place is free.
    bench.clock.advance_seconds(59);
    assert_eq!(start(&mut again, text, target.clone()).await, Ok(10));
    assert_eq!(start(&mut again, text, target).await, LIMITED);
    bench.server.shutdown().await;
}

/// Every request that needs the music program.
fn musical(text_channel_id: ChannelId, bench: &Bench) -> [PlaybackRequest; 4] {
    let playlist_id = PlaylistId::new("PLune-liste").unwrap();
    let playlist = PlaybackTarget::Playlist { playlist_id };
    let music = |target| PlaybackRequest::StartPlayback {
        text_channel_id,
        media: PlaybackMedia::Music,
        target,
    };
    [
        music(new_video(bench)),
        music(playlist.clone()),
        video(text_channel_id, playlist),
        PlaybackRequest::SearchPlayback {
            text: PlaybackSearch::new("une chanson").unwrap(),
        },
    ]
}

/// F546: without the music program, music, a playlist and a search say that it
/// is not there, or out of order once it is declared; as many times as asked,
/// without YouTube.
#[tokio::test]
async fn what_needs_the_music_program_says_so() {
    let declared = format!("{CHANNELS}[playback]\ncompanion_key = \"{KEY}\"\n");
    for (channels, reason) in [
        (CHANNELS, PlaybackFailure::MusicNotInstalled),
        (&declared, PlaybackFailure::MusicUnavailable),
    ] {
        let mut bench = Bench::with_channels(channels).await;
        let (salon, text) = (bench.channel("salon"), bench.channel("général"));
        let mut alice = bench.seated("alice", salon).await;
        for _ in 0..3 {
            for request in musical(text, &bench) {
                let (got, _) = launch(&mut alice, request).await;
                assert_eq!(got, Err(Refused::Failed(reason)));
            }
        }
        assert_eq!(bench.youtube.paths(), Vec::<String>::new());
        assert_eq!(bench.state(salon).await.current, None);
        // A video needs nothing.
        assert_eq!(start(&mut alice, text, new_video(&bench)).await, Ok(0));
        bench.server.shutdown().await;
    }
}

/// F118, F535: a video that plays is not one of the three shares of its
/// channel: three still start beside it, and one still starts beside three.
#[tokio::test]
async fn a_video_is_none_of_the_three_shares() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    let share = || ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    };
    let mut sharers = Vec::new();
    for name in ["bob", "carole", "dave", "erin"] {
        sharers.push(bench.seated(name, salon).await);
    }
    for (rank, sharer) in sharers.iter_mut().enumerate() {
        let expected = match rank {
            0..3 => Ok(()),
            _ => Err(ErrorCode::ShareLimitReached),
        };
        assert_eq!(sharer.ask(share()).await.0, expected, "{rank}");
    }
    assert_eq!(bench.state(salon).await.id(), entry, "it still plays");
    control(&mut alice, entry, PlaybackAction::Skip)
        .await
        .unwrap();
    assert_eq!(bench.launch(&mut alice, "deux").await, Ok(0));
    assert_eq!(bench.state(salon).await.titles(), ["deux"]);
    let fourth = sharers[3].ask(share()).await.0;
    assert_eq!(fourth, Err(ErrorCode::ShareLimitReached), "all three stay");
    bench.server.shutdown().await;
}
