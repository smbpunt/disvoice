//! What a synthetic session sends, and the upstream bitrate it asks for.

use std::time::{Duration, Instant};

use disvoice_protocol::{TrackRole, VideoKind, VideoVersion};
use str0m::Input;
use str0m::bwe::Bitrate;
use str0m::media::{Frequency, MediaTime};

use super::super::config;
use super::super::outgoing::Outgoing;
use super::Session;

/// Interval between two probes of a link worth less than what is sent, as in
/// the Disvoice client.
const PROBE_INTERVAL: Duration = Duration::from_millis(500);

impl Session {
    pub(super) fn want(&mut self, kind: VideoKind, versions: &[VideoVersion], now: Instant) {
        for outgoing in self.outgoing.iter_mut().filter(|sent| sent.kind == kind) {
            outgoing.want(versions.contains(&outgoing.version), now);
        }
        if kind == VideoKind::Share {
            self.sound.want(!versions.is_empty(), now);
        }
        self.desire(self.desired_kbps());
    }

    /// Bitrate of what is sent, with some room for the keyframes and the
    /// sound.
    fn desired_kbps(&self) -> u64 {
        let videos: u32 = self.outgoing.iter().map(Outgoing::kbps).sum();
        u64::from(videos) * 5 / 4
    }

    fn desire(&mut self, kbps: u64) {
        let desired = Bitrate::kbps(kbps);
        self.rtc.bwe().set_bitrate(Bitrate::kbps(0), desired);
    }

    /// Looks for more upstream bandwidth while it is short: str0m probes when
    /// the desired bitrate grows, hence its fall for one turn.
    pub(super) fn probe_if_due(&mut self, now: Instant) {
        let desired = self.desired_kbps();
        let short = self.estimate_kbps.filter(|estimate| *estimate < desired);
        let Some(estimate) = short.filter(|_| now >= self.probed_at + PROBE_INTERVAL) else {
            return;
        };
        self.probed_at = now;
        self.desire(estimate / 2);
        self.handle(Input::Timeout(now));
        self.poll();
        self.desire(desired);
    }

    /// Sends the pictures and the sound due at `now`.
    pub(super) fn send_due(&mut self, now: Instant) {
        if !*self.connected.borrow() {
            return;
        }
        let elapsed = now.saturating_duration_since(self.opened).as_micros();
        let elapsed = u64::try_from(elapsed).unwrap_or(u64::MAX);
        let ticks = |per_ms: u64| elapsed * per_ms / 1_000;
        for index in 0..self.outgoing.len() {
            let outgoing = &mut self.outgoing[index];
            let Some(departure) = outgoing.take(self.user, now) else {
                continue;
            };
            let role = config::sending(outgoing.kind, outgoing.version);
            let time = MediaTime::new(ticks(90), Frequency::NINETY_KHZ);
            let bytes = departure.payload.len() as u64;
            if self.write(role, now, time, departure.payload) {
                self.outgoing[index].left();
                self.report.sent.frames += 1;
                self.report.sent.keyframes += u64::from(departure.keyframe);
                self.report.sent.bytes += bytes;
            }
        }
        if let Some(sound) = self.sound.take(self.user, now) {
            let time = MediaTime::new(ticks(48), Frequency::FORTY_EIGHT_KHZ);
            self.write(TrackRole::ShareAudio, now, time, sound);
        }
    }

    fn write(&mut self, role: TrackRole, now: Instant, time: MediaTime, data: Vec<u8>) -> bool {
        let Some(writer) = self.line(role).and_then(|mid| self.rtc.writer(mid)) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, now, time, data).is_ok()
    }
}
