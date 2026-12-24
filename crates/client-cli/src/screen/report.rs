//! Results of the synthetic `screen` sessions: what a sharer sent, what a
//! viewer received (pure logic).

use std::time::{Duration, Instant};

use crate::synthetic;

/// Result of a sharer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SharerReport {
    /// Pictures sent.
    pub(crate) frames: u64,
    /// Keyframes sent.
    pub(crate) keyframes: u64,
    /// Keyframe requests received from the server.
    pub(crate) keyframe_requests: u64,
    /// Picture bytes sent.
    pub(crate) bytes: u64,
}

/// Result of a viewer.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewerReport {
    /// Delay between opening the session (right after `set_video_views`) and
    /// the first picture.
    pub(crate) first_frame: Option<Duration>,
    /// The first picture was a keyframe.
    pub(crate) first_is_keyframe: bool,
    /// Pictures received.
    pub(crate) frames: u64,
    /// Pictures missing according to sequence numbers, since the first received.
    pub(crate) lost: u64,
    /// Picture bytes received.
    pub(crate) bytes: u64,
    /// Time between the first and the last picture received.
    pub(crate) active: Duration,
    /// Picture delivery delays (same clock), in microseconds.
    pub(crate) delays_us: Vec<u64>,
    /// Share audio frames received.
    pub(crate) audio_frames: u64,
    last_sequence: Option<u64>,
    first_at: Option<Instant>,
}

impl ViewerReport {
    /// Records a picture received at `at` (`now_us`: same instant, wall
    /// clock); `opened`: opening of the session.
    pub(super) fn record_video(&mut self, data: &[u8], opened: Instant, at: Instant, now_us: u64) {
        let Some((header, keyframe)) = synthetic::decode_video(data) else {
            return;
        };
        let first_at = *self.first_at.get_or_insert(at);
        if self.first_frame.is_none() {
            self.first_frame = Some(at.saturating_duration_since(opened));
            self.first_is_keyframe = keyframe;
        }
        if let Some(last) = self.last_sequence
            && header.sequence > last + 1
        {
            self.lost += header.sequence - last - 1;
        }
        self.last_sequence = Some(header.sequence.max(self.last_sequence.unwrap_or(0)));
        self.frames += 1;
        self.bytes += data.len() as u64;
        self.active = at.saturating_duration_since(first_at);
        self.delays_us
            .push(now_us.saturating_sub(header.sent_at_us));
    }
}

/// Result of a `screen` session.
#[derive(Debug, Clone)]
pub(crate) enum ScreenReport {
    Sharer(SharerReport),
    Viewer(ViewerReport),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::Header;

    fn frame(sequence: u64, keyframe: bool) -> Vec<u8> {
        let header = Header {
            sender: 9,
            sequence,
            sent_at_us: 1_000,
        };
        synthetic::encode_video(header, keyframe, 500)
    }

    #[test]
    fn viewer_report_counts_first_frame_losses_and_bytes() {
        let opened = Instant::now();
        let mut report = ViewerReport::default();
        let at = |ms| opened + Duration::from_millis(ms);
        report.record_video(&frame(10, true), opened, at(400), 3_000);
        report.record_video(&frame(11, false), opened, at(433), 3_000);
        report.record_video(&frame(14, false), opened, at(533), 3_000);
        report.record_video(b"autre chose", opened, at(600), 3_000);
        assert_eq!(report.first_frame, Some(Duration::from_millis(400)));
        assert!(report.first_is_keyframe);
        assert_eq!(report.frames, 3);
        assert_eq!(report.lost, 2);
        assert_eq!(report.bytes, 1500);
        assert_eq!(report.active, Duration::from_millis(133));
        assert_eq!(report.delays_us, [2_000, 2_000, 2_000]);
    }
}
