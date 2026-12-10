//! Viewer memory bench (T31): a 1440p share watched for
//! a few minutes, each decoded image converted to BGRA as the client's
//! frame-by-frame display does. The process's resident memory is
//! sampled after warm-up then at the end; it must stay stable.
//!
//! Ignored by default (several minutes, software OpenH264 at 1440p):
//!
//! ```text
//! DISVOICE_MEMORY_SECONDS=180 cargo test --release -p disvoice-client-core \
//!     --lib the_viewer_memory_stays_stable_at_1440p -- --ignored --nocapture
//! ```
//!
//! The test process also contains the server, the pattern and the
//! sharer's encoder: the absolute figure is an upper bound of the viewer's alone.

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::super::fake::NoShareAudio;
use super::{Peer, WAIT, server};
use crate::media::{Definition, FrameSize, ShareQuality, VideoFrame};

/// Default measurement duration, warm-up included.
const DEFAULT_SECONDS: u64 = 180;

/// Warm-up: allocator, encoder and decoder buffers.
const WARM_UP: Duration = Duration::from_secs(15);

/// Interval between two samples.
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// Growth tolerated between the start and the end, in KiB.
const MAX_GROWTH_KIB: u64 = 32 * 1024;

/// Resident memory of the process, in KiB (`ps`, macOS and Linux).
fn resident_kib() -> u64 {
    let pid = std::process::id().to_string();
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap()
}

/// Duration requested by `DISVOICE_MEMORY_SECONDS`.
fn duration() -> Duration {
    let seconds = std::env::var("DISVOICE_MEMORY_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_SECONDS);
    Duration::from_secs(seconds)
}

/// Converts the image as the client's frame-by-frame display does: a fresh
/// buffer per image, which lives until the next image replaces it.
fn display(frame: &VideoFrame, shown: &mut Option<Vec<u8>>) {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    assert_eq!(bgra.len(), frame.size().pixels() * 4);
    *shown = Some(bgra);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "several-minute bench, run by hand"]
async fn the_viewer_memory_stays_stable_at_1440p() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice.quality = ShareQuality {
        definition: Definition::Source,
        ..ShareQuality::default()
    };
    alice
        .share_pattern(FrameSize::QUAD_HD, 1, Box::new(NoShareAudio))
        .await;
    let _audio = bob.watch(alice.id()).await;

    let mut frames = bob.share.frames().expect("watched share");
    let total = duration();
    let started = Instant::now();
    let mut shown = None;
    let mut converted = 0u64;
    let mut samples: Vec<(u64, u64)> = Vec::new();
    let mut next_sample = started + WARM_UP;
    while started.elapsed() < total {
        let changed = tokio::time::timeout(WAIT, frames.changed()).await;
        changed
            .expect("no more images")
            .expect("decoding thread stopped");
        let frame: Option<Arc<VideoFrame>> = frames.borrow_and_update().clone();
        if let Some(frame) = frame {
            assert_eq!(frame.size(), FrameSize::QUAD_HD, "image of another size");
            display(&frame, &mut shown);
            converted += 1;
        }
        if Instant::now() >= next_sample {
            samples.push((started.elapsed().as_secs(), resident_kib()));
            next_sample += SAMPLE_EVERY;
        }
    }
    samples.push((started.elapsed().as_secs(), resident_kib()));

    let (_, first) = samples[0];
    let (_, last) = samples[samples.len() - 1];
    let peak = samples.iter().map(|&(_, kib)| kib).max().unwrap_or(last);
    println!("T31_MEMORY images={converted} samples (s, KiB)={samples:?}");
    println!("T31_MEMORY start={first} KiB end={last} KiB peak={peak} KiB");
    assert!(converted > 0, "aucune image convertie");
    assert!(
        last <= first + MAX_GROWTH_KIB,
        "memory rising: {first} KiB then {last} KiB"
    );
}
