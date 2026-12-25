//! Bitrate cap of a screen share, end to end on a real
//! server (F125): the surplus is ignored, viewers resume on
//! a key frame after each ignored frame, and a cap changed by the
//! configuration applies live.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use common::Client;
use disvoice_client_core::Connection;
use disvoice_protocol::{ConfigText, DeletionPolicy};
use screen_common::frames::Stats;
use screen_common::gaps::assert_resumes_on_keyframes;
use screen_common::{MEDIA_WAIT, ScreenClient, seated, share, watch};
use voice_common::{Member, start_with_admin, start_with_settings};

/// Bytes per second at the minimal cap (1,000 kbit/s).
const MIN_CAP_BYTES: f64 = 125_000.0;

/// Bytes received by the viewer and sent by the sharer during
/// `duration`, measured from now.
async fn measure(sharer: &ScreenClient, viewer: &ScreenClient, duration: Duration) -> (f64, f64) {
    let from = Instant::now();
    tokio::time::sleep(duration).await;
    let to = Instant::now();
    let received = viewer.snapshot().received_between(from, to);
    let sent = sharer.snapshot().sent_between(from, to);
    (received as f64, sent as f64)
}

/// F125: what a sharer sends beyond the server cap is
/// ignored, and the viewer always resumes on a key frame after an
/// ignored frame (never a holey flow that it could not decode).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bitrate_above_the_cap_is_ignored() {
    let server = start_with_settings("share_max_bitrate_kbps = 1000").await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, 4000, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| !s.frames.is_empty())
            .await
    );
    let seconds = 4.0;
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(4)).await;
    let cap = MIN_CAP_BYTES * seconds;
    // At most the cap, plus one second of burst.
    assert!(received <= cap + MIN_CAP_BYTES, "received {received} bytes");
    assert!(sent > 3.0 * cap, "sent {sent} bytes");
    assert!(received > 0.0, "the relay keeps going under the cap");

    // A loaded machine may take longer to exceed the cap twice.
    let twice = |stats: &Stats| assert_resumes_on_keyframes(&stats.frames) >= 2;
    viewer.wait_until(MEDIA_WAIT, twice).await;
    let frames = viewer.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    let gaps = assert_resumes_on_keyframes(&frames);
    assert!(gaps >= 2, "frames must have been ignored: {gaps} gap(s)");
    assert!(sharer.snapshot().keyframe_requests >= 2);
    viewer.stop().await;
    sharer.stop().await;
}

/// Sets the bitrate cap of a share to `kbps` through `apply_config`.
async fn set_cap(chief: &mut Connection, kbps: u32) {
    let config = chief.get_config().await.unwrap();
    let setting = format!("share_max_bitrate_kbps = {kbps}");
    let text = config.toml.as_str();
    let text = if text.contains("share_max_bitrate_kbps") {
        text.lines()
            .map(|line| {
                if line.starts_with("share_max_bitrate_kbps") {
                    setting.as_str()
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.replacen(
            "config_version = 2\n",
            &format!("config_version = 2\n{setting}\n"),
            1,
        )
    };
    chief
        .apply_config(
            ConfigText::new(text).unwrap(),
            config.revision,
            DeletionPolicy::Refuse,
        )
        .await
        .unwrap();
}

/// F125: a cap changed by the configuration applies live to the
/// share in progress.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cap_changed_by_the_configuration_applies_live() {
    let admin = Client::new();
    let server = start_with_admin(&admin).await;
    let mut chief = Member::connect_as(&server, admin, "chef").await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, 4000, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );
    // Under the default cap (8,000 kbit/s), everything passes.
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(2)).await;
    assert!(
        received >= 0.8 * sent,
        "received {received} of {sent} bytes"
    );

    set_cap(&mut chief.connection, 1000).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let seconds = 4.0;
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(4)).await;
    let cap = MIN_CAP_BYTES * seconds;
    assert!(received <= cap + MIN_CAP_BYTES, "received {received} bytes");
    assert!(sent > 3.0 * cap, "sent {sent} bytes");
    assert!(received > 0.0, "the relay keeps going under the new cap");
    assert_resumes_on_keyframes(&viewer.snapshot().frames);
    viewer.stop().await;
    sharer.stop().await;
}
