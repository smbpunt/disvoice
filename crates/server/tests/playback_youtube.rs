//! What YouTube answers to a launch, against a real server and a fake YouTube
//! (F515, F520): every failure is told to the requester, adds nothing, and
//! touches nothing else; the switch of the link previews does not count
//! (F381).

mod common;
mod files_common;
mod play_common;
mod preview_common;
mod raw_common;
mod youtube_common;

use common::fake_site::Route;
use disvoice_protocol::{
    ClientMessage, ErrorCode, MessageId, PlaybackFailure, PlaybackTarget, VideoId,
};
use files_common::Session;
use play_common::{Bench, CHANNELS, Launched, Refused, launch, video};
use preview_common::{preview_of, remove, set_settings, settings};
use youtube_common::{ADDRESS, HOST, titled};

const OFF: disvoice_protocol::FeatureState = disvoice_protocol::FeatureState::Disabled;
const ON: disvoice_protocol::FeatureState = disvoice_protocol::FeatureState::Enabled;

const NOT_FOUND: Launched = Err(Refused::Failed(PlaybackFailure::NotFound));
const NOT_PLAYABLE: Launched = Err(Refused::Failed(PlaybackFailure::NotPlayable));
const UNAVAILABLE: Launched = Err(Refused::Failed(PlaybackFailure::YoutubeUnavailable));

/// Launches this video from "général".
async fn start(bench: &Bench, session: &mut Session, video_id: VideoId) -> Launched {
    let target = PlaybackTarget::Video { video_id };
    bench.clock.advance_seconds(7);
    launch(session, video(bench.channel("général"), target))
        .await
        .0
}

/// A `200` whose body has this size, title included.
fn body_of(size: usize) -> Route {
    let head = r#"{"title":"Un titre","html":""#;
    let filling = "a".repeat(size - head.len() - 2);
    Route::page("application/json", format!("{head}{filling}\"}}"))
}

/// F520: private, unknown, refused by its author, or anything else that is no
/// answer: too big, broken, without a title, elsewhere.
#[tokio::test]
async fn each_answer_of_youtube_has_its_failure() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let json = |body: &str| Route::page("application/json", body);
    let elsewhere = bench.youtube.video("Ailleurs");
    let redirect = youtube_common::oembed_path(&elsewhere);
    bench.youtube.world.resolver.set("exemple.fr", &[ADDRESS]);
    for (route, expected) in [
        (Route::status(401), NOT_PLAYABLE),
        (Route::status(400), NOT_FOUND),
        (Route::status(403), NOT_FOUND),
        (Route::status(404), NOT_FOUND),
        (Route::status(429), UNAVAILABLE),
        (Route::status(500), UNAVAILABLE),
        (Route::status(204), UNAVAILABLE),
        // To itself, or to another site: neither is followed.
        (Route::redirect(&redirect), UNAVAILABLE),
        (Route::redirect("https://exemple.fr/"), UNAVAILABLE),
        (body_of(64 * 1024 + 1), UNAVAILABLE),
        (json("{\"title\":\"Un ti"), UNAVAILABLE),
        (json("<html><title>Un titre</title></html>"), UNAVAILABLE),
        (json("[]"), UNAVAILABLE),
        (json("{}"), UNAVAILABLE),
        (json("{\"title\":42}"), UNAVAILABLE),
        (json("{\"title\":\" \\u202e \"}"), UNAVAILABLE),
        (Route::Raw(b"pas du HTTP".to_vec()), UNAVAILABLE),
        (Route::Raw(Vec::new()), UNAVAILABLE),
    ] {
        let shown = format!("{route:?}");
        let video_id = bench.youtube.answering(route);
        let got = start(&bench, &mut alice, video_id).await;
        assert_eq!(got, expected, "{shown:.100}");
    }
    assert_eq!(bench.youtube.world.resolver.calls("exemple.fr"), 0);
    assert!(!bench.youtube.paths().contains(&redirect));
    assert_eq!(bench.state(salon).await.current, None);
    // The largest answer accepted.
    let video_id = bench.youtube.answering(body_of(64 * 1024));
    assert_eq!(start(&bench, &mut alice, video_id).await, Ok(0));
    bench.server.shutdown().await;
}

/// F405, F426: a YouTube that does not exist, that is a machine of the
/// network, that is another, or that is closed.
#[tokio::test]
async fn a_false_youtube_is_not_believed() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let world = &bench.youtube.world;
    let video_id = bench.youtube.video("Un titre");
    let private: [&[&str]; 4] = [&[], &["127.0.0.1"], &["192.168.1.10"], &[ADDRESS, "::1"]];
    for addresses in private {
        world.resolver.set(HOST, addresses);
        let got = start(&bench, &mut alice, video_id.clone()).await;
        assert_eq!(got, UNAVAILABLE, "{addresses:?}");
    }
    assert_eq!(world.net.connections(), 0);
    world.resolver.set(HOST, &[ADDRESS]);
    for acceptor in [
        world.authority.acceptor(&["exemple.fr"]),
        world.authority.expired_acceptor(&[HOST]),
        common::fake_tls::self_signed_acceptor(&[HOST]),
    ] {
        world.net.tls(ADDRESS, acceptor);
        let got = start(&bench, &mut alice, video_id.clone()).await;
        assert_eq!(got, UNAVAILABLE);
    }
    assert_eq!(bench.youtube.paths(), Vec::<String>::new());
    youtube_common::open_on(world);
    world.net.unreachable(ADDRESS);
    assert_eq!(start(&bench, &mut alice, video_id).await, UNAVAILABLE);
    assert_eq!(bench.state(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F381: the link previews switched off, or YouTube blocked for them, a video
/// is launched all the same.
#[tokio::test]
async fn the_settings_of_the_previews_do_not_count() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for (place, settings) in [
        settings(OFF, &[], &[]),
        settings(ON, &[], &["youtube.com"]),
        settings(ON, &["exemple.fr"], &[]),
    ]
    .into_iter()
    .enumerate()
    {
        set_settings(&mut bench.root, settings).await.unwrap();
        let launched = bench.launch(&mut alice, "Un titre").await;
        assert_eq!(launched, Ok(place as u64));
    }
    bench.server.shutdown().await;
}

/// F518: the video of the preview of a message, from its channel only; a
/// message without one, or whose preview shows something else, launches
/// nothing.
#[tokio::test]
async fn a_preview_is_watched_together() {
    let text = "[[channels]]\nname = \"autre\"\ntype = \"text\"\n";
    let mut bench = Bench::with_channels(&format!("{CHANNELS}{text}")).await;
    let (salon, general) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let target = |message_id: MessageId| PlaybackTarget::Message { message_id };
    let invalid = Err(Refused::Error(ErrorCode::InvalidState));

    let video_id = bench.youtube.video("De l'aperçu");
    let link = format!(
        "Regarde https://www.youtube.com/watch?v={}",
        video_id.as_str()
    );
    let shown = bench.root.send(general, Some(&link), &[]).await.unwrap();
    preview_of(&mut alice, shown.id).await;
    let plain = bench
        .root
        .send(general, Some("sans lien"), &[])
        .await
        .unwrap();
    let path = "/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fplaylist%3Flist%3DPLliste";
    bench.youtube.world.site.route(path, titled("Une liste"));
    let link = "https://www.youtube.com/playlist?list=PLliste";
    let list = bench.root.send(general, Some(link), &[]).await.unwrap();
    preview_of(&mut alice, list.id).await;

    for message in [plain.id, list.id] {
        let request = video(general, target(message));
        assert_eq!(launch(&mut alice, request).await.0, invalid);
    }
    let elsewhere = video(bench.channel("autre"), target(shown.id));
    let not_found = Err(Refused::Error(ErrorCode::NotFound));
    assert_eq!(launch(&mut alice, elsewhere).await.0, not_found);
    let request = video(general, target(shown.id));
    assert_eq!(launch(&mut alice, request.clone()).await.0, Ok(0));
    let current = bench.state(salon).await.current.unwrap().entry;
    assert_eq!(
        (current.video_id, current.title.as_str()),
        (video_id, "De l'aperçu")
    );

    // Removed, then its message deleted.
    remove(&mut bench.root, shown.id).await.unwrap();
    assert_eq!(launch(&mut alice, request.clone()).await.0, invalid);
    let message_id = shown.id;
    let delete = ClientMessage::DeleteMessage { message_id };
    bench.root.ask(delete).await.0.unwrap();
    assert_eq!(launch(&mut alice, request).await.0, not_found);
    bench.server.shutdown().await;
}
