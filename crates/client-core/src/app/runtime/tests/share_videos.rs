//! Decoders that open while something else changes, without a server.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use disvoice_protocol::{UserId, VideoView};
use tokio::sync::mpsc;

use crate::app::model::ShareEvent;
use crate::app::runtime::share::{Screen, ShareDriver};
use crate::media::fake_backend::FakeShareSystem;
use crate::media::views::ViewList;
use crate::media::{MediaError, ScreenShare, VideoId, ViewDecoder};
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
