//! Video summary of the load test (`--screen`): pure logic. First picture
//! after `set_video_views`, lost pictures, bitrate relayed to viewers and
//! picture delivery delay.

use super::client::ClientResult;
use super::stats::{Delays, ms};
use crate::screen::{ScreenReport, SharerReport, ViewerReport};

/// Video summary of all clients.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct VideoSummary {
    /// Sharers.
    pub(super) sharers: usize,
    /// Viewers.
    pub(super) viewers: usize,
    /// Viewers that received no picture.
    pub(super) blind: usize,
    /// Viewers whose first picture was not a keyframe.
    pub(super) not_keyframe_first: usize,
    /// First picture after `set_video_views`, in microseconds.
    pub(super) first_frame: Option<Delays>,
    /// Pictures received by all viewers together.
    pub(super) frames: u64,
    /// Pictures missing at the viewers.
    pub(super) lost: u64,
    /// Bitrate relayed to all viewers together, in Mbit/s.
    pub(super) relayed_mbps: f64,
    /// Picture delivery delay, in microseconds.
    pub(super) delays: Option<Delays>,
    /// What the sharers sent.
    pub(super) sent: SharerReport,
    /// Share audio frames received.
    pub(super) audio_frames: u64,
}

/// Video summary; `None` without any `screen` session.
pub(super) fn summarize(clients: &[ClientResult]) -> Option<VideoSummary> {
    let mut sharers = Vec::new();
    let mut viewers: Vec<&ViewerReport> = Vec::new();
    for report in clients.iter().filter_map(|client| client.screen.as_ref()) {
        match report {
            ScreenReport::Sharer(sharer) => sharers.push(*sharer),
            ScreenReport::Viewer(viewer) => viewers.push(viewer),
        }
    }
    if sharers.is_empty() && viewers.is_empty() {
        return None;
    }
    let first_frames = viewers
        .iter()
        .filter_map(|viewer| viewer.first_frame)
        .map(|delay| u64::try_from(delay.as_micros()).unwrap_or(u64::MAX))
        .collect();
    let relayed_bits_per_second: f64 = viewers
        .iter()
        .filter(|viewer| !viewer.active.is_zero())
        .map(|viewer| viewer.bytes as f64 * 8.0 / viewer.active.as_secs_f64())
        .sum();
    Some(VideoSummary {
        sharers: sharers.len(),
        viewers: viewers.len(),
        blind: viewers.iter().filter(|viewer| viewer.frames == 0).count(),
        not_keyframe_first: viewers
            .iter()
            .filter(|viewer| viewer.frames > 0 && !viewer.first_is_keyframe)
            .count(),
        first_frame: Delays::of(first_frames),
        frames: viewers.iter().map(|viewer| viewer.frames).sum(),
        lost: viewers.iter().map(|viewer| viewer.lost).sum(),
        relayed_mbps: relayed_bits_per_second / 1e6,
        delays: Delays::of(
            viewers
                .iter()
                .flat_map(|viewer| viewer.delays_us.iter().copied())
                .collect(),
        ),
        sent: total_sent(&sharers),
        audio_frames: viewers.iter().map(|viewer| viewer.audio_frames).sum(),
    })
}

/// What all the sharers sent.
fn total_sent(sharers: &[SharerReport]) -> SharerReport {
    sharers
        .iter()
        .fold(SharerReport::default(), |total, sharer| SharerReport {
            frames: total.frames + sharer.frames,
            keyframes: total.keyframes + sharer.keyframes,
            keyframe_requests: total.keyframe_requests + sharer.keyframe_requests,
            bytes: total.bytes + sharer.bytes,
        })
}

/// Crossed video threshold.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum VideoFailure {
    /// Some viewers received nothing.
    Blind(usize),
    /// Some viewers did not start with a keyframe.
    NotKeyframeFirst(usize),
    /// Pictures missing at the viewers.
    Lost(u64),
    /// First picture too late at the 95th percentile (ms).
    FirstFrame(f64),
}

impl VideoFailure {
    /// Description for the report.
    pub(super) fn describe(&self, max_first_frame_ms: f64) -> String {
        match self {
            Self::Blind(count) => format!("{count} spectateur(s) sans aucune image"),
            Self::NotKeyframeFirst(count) => {
                format!("{count} spectateur(s) sans image clé en premier")
            }
            Self::Lost(count) => format!("{count} image(s) perdue(s)"),
            Self::FirstFrame(p95) => {
                format!("première image p95 {p95:.0} ms > {max_first_frame_ms} ms")
            }
        }
    }
}

/// Crossed video thresholds; empty if the measurement succeeds.
pub(super) fn verdict(summary: &VideoSummary, max_first_frame_ms: f64) -> Vec<VideoFailure> {
    let mut failures = Vec::new();
    if summary.blind > 0 {
        failures.push(VideoFailure::Blind(summary.blind));
    }
    if summary.not_keyframe_first > 0 {
        failures.push(VideoFailure::NotKeyframeFirst(summary.not_keyframe_first));
    }
    if summary.lost > 0 {
        failures.push(VideoFailure::Lost(summary.lost));
    }
    if let Some(first) = summary.first_frame {
        let p95 = ms(first.p95_us);
        if p95 > max_first_frame_ms {
            failures.push(VideoFailure::FirstFrame(p95));
        }
    }
    failures
}

/// Prints the video summary.
pub(super) fn print(summary: &VideoSummary) {
    println!(
        "Vidéo : {} partages, {} spectateurs ; envoyé {} images ({} images clés, {} demandes \
         d'image clé reçues), {:.1} Mo",
        summary.sharers,
        summary.viewers,
        summary.sent.frames,
        summary.sent.keyframes,
        summary.sent.keyframe_requests,
        summary.sent.bytes as f64 / 1e6
    );
    match summary.first_frame {
        Some(first) => println!(
            "Première image après set_video_views : médiane {:.0} ms, p95 {:.0} ms, max {:.0} ms ; \
             {} spectateur(s) sans image, {} sans image clé en premier",
            ms(first.median_us),
            ms(first.p95_us),
            ms(first.max_us),
            summary.blind,
            summary.not_keyframe_first
        ),
        None => println!("Première image après set_video_views : aucune image reçue"),
    }
    let expected = summary.frames + summary.lost;
    let lost_percent = if expected == 0 {
        0.0
    } else {
        summary.lost as f64 * 100.0 / expected as f64
    };
    println!(
        "Images reçues : {}, perdues {} ({lost_percent:.3} %) ; débit relayé {:.1} Mbit/s ; \
         son des partages {} trames",
        summary.frames, summary.lost, summary.relayed_mbps, summary.audio_frames
    );
    if let Some(delays) = summary.delays {
        println!(
            "Délai des images (émission → réception, même machine) : médiane {:.2} ms, \
             p95 {:.2} ms, max {:.2} ms",
            ms(delays.median_us),
            ms(delays.p95_us),
            ms(delays.max_us)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_requires_whole_streams_and_a_quick_first_image() {
        let first = |p95_us| Delays {
            median_us: p95_us / 2,
            p95_us,
            max_us: p95_us,
        };
        let summary = VideoSummary {
            sharers: 3,
            viewers: 30,
            blind: 0,
            not_keyframe_first: 0,
            first_frame: Some(first(600_000)),
            frames: 1000,
            lost: 0,
            relayed_mbps: 180.0,
            delays: None,
            sent: SharerReport::default(),
            audio_frames: 0,
        };
        assert!(verdict(&summary, 1000.0).is_empty());
        let late = VideoSummary {
            blind: 2,
            first_frame: Some(first(1_500_000)),
            ..summary.clone()
        };
        assert_eq!(
            verdict(&late, 1000.0),
            [VideoFailure::Blind(2), VideoFailure::FirstFrame(1500.0)]
        );
        let broken = VideoSummary {
            not_keyframe_first: 1,
            lost: 3,
            ..summary
        };
        assert_eq!(
            verdict(&broken, 1000.0),
            [VideoFailure::NotKeyframeFirst(1), VideoFailure::Lost(3)]
        );
    }
}
