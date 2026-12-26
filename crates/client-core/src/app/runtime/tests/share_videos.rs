//! Decoders that open while something else changes, and what the interface
//! follows of the watched videos, without a server.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use disvoice_protocol::{ShareAudio, UserId, VideoView};
use tokio::sync::{mpsc, watch};

use crate::app::model::ShareEvent;
use crate::app::runtime::share::{Screen, ShareDriver};
use crate::app::runtime::{VideoFeed, WatchedVideo};
use crate::media::fake::{StereoBeep, TestPattern, pattern, read_pattern};
use crate::media::fake_backend::FakeShareSystem;
use crate::media::views::ViewList;
use crate::media::{
    FrameSize, MediaError, Picture, PreparedShare, ScreenShare, ShareInputs, ShareQuality,
    SharedSound, VideoId, ViewDecoder,
};
use crate::servers::ServerId;

/// Chain that receives the share of user 2, its decoder not open yet.
async fn opening() -> (ShareDriver, VideoView) {
    let (mut driver, _feeds) = ShareDriver::new(None);
    let me = UserId::new(1).unwrap();
    let share = ScreenShare::open(IpAddr::V4(Ipv4Addr::LOCALHOST), me);
    let mut screen = Screen::new(ServerId(1), share.await.unwrap());
    let mut views = ViewList::default();
    views.watch(Some(UserId::new(2).unwrap()));
    let added = screen.share.receive(views.wanted()).await.unwrap();
    driver.screen = Some(screen);
    (driver, added[0])
}

fn decoder() -> Result<ViewDecoder, MediaError> {
    ViewDecoder::open(Arc::new(FakeShareSystem::new(1)))
}

async fn opened(
    driver: &mut ShareDriver,
    view: &VideoView,
    decoder: Result<ViewDecoder, MediaError>,
) -> Option<ShareEvent> {
    let (audio, _) = mpsc::channel(1);
    driver.decoder_opened(view, decoder, audio).await
}

/// Lost while the decoder opens, the session says so itself and is opened
/// again: the video is not reported as impossible to decode. Closed, or with a
/// decoder for another view, there is nothing to say either.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_decoder_that_does_not_open_is_reported() {
    let (mut driver, view) = opening().await;
    let broken = || Err(MediaError::Codec("broken".into()));
    let old = VideoView {
        mark: view.mark.next(),
        ..view
    };
    assert!(opened(&mut driver, &old, broken()).await.is_none());
    let failed = opened(&mut driver, &view, broken()).await;
    assert!(
        matches!(failed, Some(ShareEvent::ViewFailed(video, _)) if video == VideoId::of(&view))
    );
    crate::media::lose(driver.screen.as_ref().unwrap().share.session()).await;
    assert!(opened(&mut driver, &view, decoder()).await.is_none());
    driver.screen = None;
    assert!(opened(&mut driver, &view, decoder()).await.is_none());
}

/// A place on screen follows its video and no other: pictures there already,
/// new ones, video gone, then watched again.
#[tokio::test]
async fn a_feed_follows_one_video_when_it_goes_and_comes_back() {
    let video = |id| VideoId::share(UserId::new(id).unwrap());
    let picture = |tag| {
        let frame = pattern(FrameSize::new(640, 360).unwrap(), tag, 0);
        Some(Picture::Frame(Arc::new(frame)))
    };
    let tag = |picture: Option<Option<Picture>>| {
        let picture = picture.expect("still followed");
        picture.map(|picture| read_pattern(picture.frame()).0)
    };
    let watched = |id, pictures| WatchedVideo {
        video: video(id),
        pictures,
    };
    let (publisher, videos) = watch::channel(Vec::new());
    let mut feed = VideoFeed::new(videos, video(1));
    let (first, pictures) = watch::channel(picture(1));
    let (other, others) = watch::channel(picture(2));
    publisher.send_replace(vec![watched(2, others), watched(1, pictures.clone())]);
    assert_eq!(tag(feed.next().await), Some(1), "there already");
    other.send_replace(picture(3));
    first.send_replace(picture(4));
    assert_eq!(tag(feed.next().await), Some(4));
    // The other one goes away: nothing changes for this one.
    publisher.send_replace(vec![watched(1, pictures)]);
    first.send_replace(picture(5));
    assert_eq!(tag(feed.next().await), Some(5));

    drop(first);
    publisher.send_replace(Vec::new());
    assert_eq!(tag(feed.next().await), None);
    let (again, pictures) = watch::channel(None);
    publisher.send_replace(vec![watched(1, pictures)]);
    assert_eq!(tag(feed.next().await), None, "no picture yet");
    again.send_replace(picture(6));
    assert_eq!(tag(feed.next().await), Some(6));
    drop(publisher);
    assert!(feed.next().await.is_none(), "engine stopped");
}

/// What the engine says of the sound of my shares holds for the one announced,
/// whether it was said before or is said after: it comes from the same switch.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_announced_is_heard_through_the_switch_of_the_engine() {
    let (mut driver, _feeds) = ShareDriver::new(None);
    for before in [SharedSound::Silence, SharedSound::Captured] {
        driver.sound.set(before);
        let size = FrameSize::new(64, 64).unwrap();
        let inputs = ShareInputs {
            screen: Box::new(TestPattern::new(size, 1)),
            audio: Some(Box::new(StereoBeep::default())),
            codecs: Arc::new(FakeShareSystem::new(1)),
            quality: ShareQuality::default(),
        };
        driver.prepared = Some(PreparedShare::start(inputs).await.unwrap());
        driver.announce(ShareAudio::WithAudio);
        let announced = driver.announced.take().unwrap();
        assert_eq!(announced.sound(), before);
        for after in [SharedSound::Silence, SharedSound::Captured] {
            driver.sound.set(after);
            assert_eq!(announced.sound(), after);
        }
    }
}
