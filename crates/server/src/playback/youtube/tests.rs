//! What the requester is told of a call, and the calls at the same time; the
//! answers of a site are tried in `tests/playback_youtube.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::time::Instant;

use super::*;
use crate::outbound::{Authorities, LOAD_TIME, ResolveFuture, ResolveName, TcpConnector};

/// Counts the calls and never answers them.
#[derive(Default)]
struct Hanging(AtomicUsize);

impl ResolveName for Hanging {
    fn resolve<'a>(&'a self, _name: &'a str, _port: u16) -> ResolveFuture<'a> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::pending())
    }
}

fn hanging() -> (Arc<Hanging>, Youtube) {
    let resolver = Arc::new(Hanging::default());
    let outbound = Outbound::new(
        Arc::clone(&resolver) as Arc<dyn ResolveName>,
        Arc::new(TcpConnector),
        &Authorities::webpki(),
    );
    let (_, announced) = tokio::sync::watch::channel(None);
    let own = OwnAddresses::new(announced, [[127, 0, 0, 1].into(); 2]);
    (resolver, Youtube::new(outbound, own))
}

/// F520: what each answer of YouTube becomes for the requester.
#[test]
fn each_failure_is_told_apart() {
    use PlaybackFailure::{NotFound, NotPlayable, YoutubeUnavailable};
    let status = |code| Failed::Call(OutboundError::Status(code)).told();
    assert_eq!(status(401), NotPlayable);
    for code in [400, 403, 404] {
        assert_eq!(status(code), NotFound);
    }
    for code in [204, 402, 429, 500, 503] {
        assert_eq!(status(code), YoutubeUnavailable);
    }
    for error in [
        OutboundError::Resolution,
        OutboundError::Deadline,
        OutboundError::Redirects,
        OutboundError::TooLarge,
        OutboundError::RefusedAddress,
    ] {
        assert_eq!(Failed::Call(error).told(), YoutubeUnavailable);
    }
    assert_eq!(Failed::Unreadable.told(), YoutubeUnavailable);
}

/// A YouTube that never answers: a few calls at once whatever is asked, and
/// each of them, its wait included, over at the same deadline.
#[tokio::test(start_paused = true)]
async fn the_calls_are_bounded_in_number_and_in_time() {
    let (resolver, youtube) = hanging();
    let video = VideoId::new("dQw4w9WgXcQ").unwrap();
    let started = Instant::now();
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..CALLS * 3 {
        let (youtube, video) = (youtube.clone(), video.clone());
        calls.spawn(async move { youtube.title(&video).await });
    }
    tokio::time::sleep(LOAD_TIME / 2).await;
    assert_eq!(resolver.0.load(Ordering::SeqCst), CALLS);
    for told in calls.join_all().await {
        assert_eq!(told, Err(PlaybackFailure::YoutubeUnavailable));
    }
    assert_eq!(started.elapsed(), LOAD_TIME);
}
