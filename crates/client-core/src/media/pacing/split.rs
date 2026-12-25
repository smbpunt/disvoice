//! Share-out of the upstream link between what a session sends, pure logic:
//! one estimate for all, given in this order: sound of the share, light
//! versions, webcam, and the rest to the full version of the share (F457,
//! F468). The light versions are what several viewers see at once, the share is
//! what can be blurred.

use disvoice_protocol::{VideoKind, VideoVersion};

use super::SHARE_AUDIO_KBPS;

/// Share of the bandwidth estimate left to the images: the estimate
/// also counts sound, RTP headers and retransmissions.
const ESTIMATE_SHARE_PERCENT: u32 = 85;

/// Bitrate looked for on the link to carry the light version of a share and
/// its sound, headers included, in kbit/s (T164).
const LIGHT_SHARE_DESIRED_KBPS: u32 = 1_000;

/// Bandwidth estimate retained at most, in kbit/s (1 Gbit/s):
/// well beyond the highest server ceiling (20,000 kbit/s), it bounds
/// a value coming from the network before any computation.
pub(super) const MAX_ESTIMATE_KBPS: u32 = 1_000_000;

/// Who is served first.
const ORDER: [(VideoKind, VideoVersion); 4] = [
    (VideoKind::Share, VideoVersion::Light),
    (VideoKind::Webcam, VideoVersion::Light),
    (VideoKind::Webcam, VideoVersion::Full),
    (VideoKind::Share, VideoVersion::Full),
];

/// Target bitrate of each version of a video that someone receives, in
/// kbit/s; `None` when nobody does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct VideoDemand {
    pub(crate) full: Option<u32>,
    pub(crate) light: Option<u32>,
}

/// All that a session would like to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Demand {
    pub(crate) share: VideoDemand,
    pub(crate) webcam: VideoDemand,
}

impl Demand {
    fn target_kbps(&self, kind: VideoKind, version: VideoVersion) -> Option<u32> {
        let video = match kind {
            VideoKind::Share => self.share,
            VideoKind::Webcam => self.webcam,
        };
        match version {
            VideoVersion::Full => video.full,
            VideoVersion::Light => video.light,
        }
    }

    fn sound_kbps(&self) -> u32 {
        if self.share == VideoDemand::default() {
            0
        } else {
            SHARE_AUDIO_KBPS
        }
    }

    /// Bitrate left to the images of a version, in kbit/s, on a link estimated
    /// at `estimate_kbps`.
    pub(crate) fn room(&self, kind: VideoKind, version: VideoVersion, estimate_kbps: u32) -> u32 {
        let images = estimate_kbps.min(MAX_ESTIMATE_KBPS) * ESTIMATE_SHARE_PERCENT / 100;
        ORDER
            .iter()
            .take_while(|served| **served != (kind, version))
            .filter_map(|(kind, version)| self.target_kbps(*kind, *version))
            .fold(
                images.saturating_sub(self.sound_kbps()),
                u32::saturating_sub,
            )
    }

    /// Bitrate the link must carry for all of it to go out at its target, in
    /// kbit/s; 0 when nobody receives anything.
    pub(crate) fn desired_kbps(&self) -> u32 {
        // The estimate from which `Pacing::target` gives the full average
        // bitrate; the peaks may stay limited.
        let link = |sent: u32| (sent * 100).div_ceil(ESTIMATE_SHARE_PERCENT);
        let share_light = self.share.light.map(|_| LIGHT_SHARE_DESIRED_KBPS);
        let share_full = self.share.full.map(|kbps| link(kbps + SHARE_AUDIO_KBPS));
        let webcam = [self.webcam.light, self.webcam.full].map(|target| target.map(link));
        let all = [share_light, share_full].into_iter().chain(webcam);
        all.flatten().sum()
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{VideoLimits, WantedVersions};

    use super::super::{ShareQuality, Terms};
    use super::*;

    const FULL: VideoVersion = VideoVersion::Full;
    const LIGHT: VideoVersion = VideoVersion::Light;

    fn share(versions: &[VideoVersion]) -> VideoDemand {
        let terms = Terms::share(ShareQuality::default(), &VideoLimits::default());
        terms.demand(&WantedVersions::new(versions.to_vec()).unwrap())
    }

    /// F468: the sound first, then the light version at its target, and the
    /// full version has what is left, down to nothing.
    #[test]
    fn the_light_version_is_served_before_the_full_one() {
        let alone = Demand {
            share: share(&[FULL]),
            ..Demand::default()
        };
        let both = Demand {
            share: share(&[FULL, LIGHT]),
            ..Demand::default()
        };
        for estimate in [0, 100, 500, 1_000, 2_000, 6_000, 50_000, u32::MAX] {
            let images = alone.room(VideoKind::Share, FULL, estimate);
            assert_eq!(both.room(VideoKind::Share, LIGHT, estimate), images);
            let left = both.room(VideoKind::Share, FULL, estimate);
            assert_eq!(images - left, images.min(800));
            let sent = images + SHARE_AUDIO_KBPS;
            assert!(images == 0 || sent <= estimate, "{estimate} kbit/s");
        }
        let left = both.room(VideoKind::Share, FULL, 2_000);
        assert_eq!(left, 2_000 * 85 / 100 - 128 - 800);
        assert_eq!(both.room(VideoKind::Share, FULL, 1_000), 0);
    }

    /// F457: a webcam and a share at once: the webcam keeps its bitrate, the
    /// share has the rest, and nothing is counted twice nor for nobody.
    #[test]
    fn a_webcam_is_served_before_the_full_version_of_the_share() {
        let webcam = VideoDemand {
            full: Some(1_500),
            light: Some(300),
        };
        let demand = Demand {
            share: share(&[FULL, LIGHT]),
            webcam,
        };
        let rooms = |demand: &Demand, estimate| {
            ORDER.map(|(kind, version)| demand.room(kind, version, estimate))
        };
        let images = 10_000 * 85 / 100 - 128;
        let left = [images, images - 800, images - 1_100, images - 2_600];
        assert_eq!(rooms(&demand, 10_000), left);
        // Short of everything: the last ones served have nothing.
        assert_eq!(rooms(&demand, 1_500), [1_147, 347, 47, 0]);
        // At the desired bitrate, everything goes out at its target.
        let enough = rooms(&demand, demand.desired_kbps());
        let targets = [800, 300, 1_500, 4_000];
        assert!(enough.iter().zip(targets).all(|(room, kbps)| *room >= kbps));

        let alone = Demand {
            webcam,
            ..Demand::default()
        };
        assert_eq!(alone.room(VideoKind::Webcam, LIGHT, 1_000), 850, "no sound");
        assert_eq!(alone.room(VideoKind::Webcam, FULL, 1_000), 550);
        assert_eq!(alone.desired_kbps(), 353 + 1_765);
        assert_eq!(Demand::default().desired_kbps(), 0);
    }
}
