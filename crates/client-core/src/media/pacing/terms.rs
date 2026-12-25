//! What an outgoing video may be, pure logic: from the quality chosen by its
//! sender and the limits of the server (F472, F473), the box its images fit in,
//! what is asked of the encoder and the ceiling of each version. Limits
//! lowered during the video apply from the next image on.

use disvoice_protocol::{
    LIGHT_FRAME_RATE, LIGHT_SHARE_MAX_KBPS, LIGHT_SHARE_SIZE, LIGHT_WEBCAM_MAX_KBPS,
    LIGHT_WEBCAM_SIZE, VideoDefinition, VideoLimits, VideoVersion, WEBCAM_FRAME_RATE,
    WantedVersions, WebcamDefinition,
};

use super::split::VideoDemand;
use super::{EncoderTarget, SHARE_AUDIO_KBPS, ShareQuality};
use crate::media::frame::FrameSize;

/// Share of the ceiling (sound deducted) left to the encoder: its regulation
/// sometimes overshoots the target.
const CAP_HEADROOM_PERCENT: u32 = 85;

/// What the light version of a share aims at, whatever the quality chosen
/// (F468).
const LIGHT_SHARE_AIM: EncoderTarget = EncoderTarget {
    bitrate_kbps: 800,
    max_bitrate_kbps: LIGHT_SHARE_MAX_KBPS,
    frame_rate: LIGHT_FRAME_RATE,
};

/// Same, for a webcam.
const LIGHT_WEBCAM_AIM: EncoderTarget = EncoderTarget {
    bitrate_kbps: 300,
    max_bitrate_kbps: LIGHT_WEBCAM_MAX_KBPS,
    frame_rate: LIGHT_FRAME_RATE,
};

/// What one version of a video may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VersionTerms {
    /// Box in which the images fit.
    pub(crate) bounds: FrameSize,
    /// What it is encoded at when nothing limits it.
    pub(super) aim: EncoderTarget,
    /// Server's ceiling for this version, in kbit/s.
    pub(super) cap_kbps: u32,
    /// What the sound takes under that ceiling, in kbit/s.
    sound_kbps: u32,
}

impl VersionTerms {
    /// What the ceiling leaves to the encoder, in kbit/s.
    pub(super) fn room_kbps(&self) -> u32 {
        self.cap_kbps.saturating_sub(self.sound_kbps) * CAP_HEADROOM_PERCENT / 100
    }

    /// Bitrate this version goes out at on a link that carries it.
    fn target_kbps(&self) -> u32 {
        self.aim.bitrate_kbps.min(self.room_kbps())
    }
}

/// What both versions of an outgoing video may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Terms {
    full: VersionTerms,
    light: VersionTerms,
}

impl Terms {
    /// Share in the quality chosen, under the limits of the server.
    pub(crate) fn share(quality: ShareQuality, limits: &VideoLimits) -> Self {
        let quality = quality.within(limits);
        let cap_kbps = limits.share_bitrate.kbps();
        Self {
            full: VersionTerms {
                bounds: quality.definition.max_size(),
                aim: quality.aim(),
                cap_kbps,
                sound_kbps: SHARE_AUDIO_KBPS,
            },
            light: VersionTerms {
                bounds: FrameSize::constant(LIGHT_SHARE_SIZE),
                aim: LIGHT_SHARE_AIM,
                cap_kbps: cap_kbps.min(LIGHT_SHARE_MAX_KBPS),
                sound_kbps: SHARE_AUDIO_KBPS,
            },
        }
    }

    /// Webcam in the definition chosen, under the limits of the server.
    pub(crate) fn webcam(definition: WebcamDefinition, limits: &VideoLimits) -> Self {
        let definition = definition.min(limits.webcam_definition).get();
        let bitrate_kbps = match definition {
            VideoDefinition::P480 => 800,
            VideoDefinition::P720 => 1_500,
            VideoDefinition::P1080 | VideoDefinition::P1440 => 3_000,
        };
        // At most 6,000: checked at its construction.
        let cap_kbps = limits.webcam_bitrate.get() as u32;
        Self {
            full: VersionTerms {
                bounds: FrameSize::of(definition),
                aim: EncoderTarget {
                    bitrate_kbps,
                    max_bitrate_kbps: bitrate_kbps * 3 / 2,
                    frame_rate: WEBCAM_FRAME_RATE,
                },
                cap_kbps,
                sound_kbps: 0,
            },
            light: VersionTerms {
                bounds: FrameSize::constant(LIGHT_WEBCAM_SIZE),
                aim: LIGHT_WEBCAM_AIM,
                cap_kbps: cap_kbps.min(LIGHT_WEBCAM_MAX_KBPS),
                sound_kbps: 0,
            },
        }
    }

    /// Those of this version.
    pub(crate) fn version(&self, version: VideoVersion) -> &VersionTerms {
        match version {
            VideoVersion::Full => &self.full,
            VideoVersion::Light => &self.light,
        }
    }

    /// What the versions someone receives need of the link.
    pub(crate) fn demand(&self, wanted: &WantedVersions) -> VideoDemand {
        let target = |version: VideoVersion| {
            let received = wanted.as_slice().contains(&version);
            received.then(|| self.version(version).target_kbps())
        };
        VideoDemand {
            full: target(VideoVersion::Full),
            light: target(VideoVersion::Light),
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{FrameRate, ShareDefinition, WebcamBitrate};

    use super::*;
    use crate::media::{Definition, Smoothness};

    const FULL: VideoVersion = VideoVersion::Full;
    const LIGHT: VideoVersion = VideoVersion::Light;

    fn webcam(definition: VideoDefinition) -> WebcamDefinition {
        WebcamDefinition::new(definition).unwrap()
    }

    fn size(terms: &Terms, version: VideoVersion) -> (u32, u32) {
        let bounds = terms.version(version).bounds;
        (bounds.width(), bounds.height())
    }

    /// F472: the limits of the server bound the quality chosen, which comes
    /// back with them; a share chosen lower stays as it is.
    #[test]
    fn a_share_stays_under_the_limits_of_the_server() {
        let best = ShareQuality {
            definition: Definition::Source,
            smoothness: Smoothness::Fluid,
        };
        let open = VideoLimits::default();
        let terms = Terms::share(best, &open);
        assert_eq!(size(&terms, FULL), (2560, 1440));
        assert_eq!(terms.version(FULL).aim.frame_rate, 60);
        let low = VideoLimits {
            share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
            share_frame_rate: FrameRate::Fps30,
            ..open
        };
        let terms = Terms::share(best, &low);
        assert_eq!(size(&terms, FULL), (1280, 720));
        // The bitrates of a 720p share, not those of the one chosen.
        let aim = terms.version(FULL).aim;
        assert_eq!((aim.bitrate_kbps, aim.max_bitrate_kbps), (2_500, 4_000));
        assert_eq!(aim.frame_rate, 30);
        assert_eq!(size(&terms, LIGHT), LIGHT_SHARE_SIZE);
        let smooth_hd = ShareQuality {
            definition: Definition::Hd,
            smoothness: Smoothness::Fluid,
        };
        let aim = Terms::share(smooth_hd, &open).version(FULL).aim;
        assert_eq!((aim.bitrate_kbps, aim.max_bitrate_kbps), (4_000, 6_000));
        assert_eq!(aim.frame_rate, 60);
        let standard = Terms::share(ShareQuality::default(), &open);
        assert_eq!(size(&standard, FULL), (1920, 1080));
        assert_eq!(standard.version(FULL).aim.frame_rate, 30);
    }

    /// F471, F473: 30 frames per second whatever the definition, which stays
    /// under that of the server, like the bitrate; a small version of its own.
    #[test]
    fn a_webcam_stays_under_the_limits_of_the_server() {
        let open = VideoLimits::default();
        for (definition, box_, kbps) in [
            (VideoDefinition::P480, (854, 480), 800),
            (VideoDefinition::P720, (1280, 720), 1_500),
            // The peaks and the margin stay under 3,000 kbit/s.
            (VideoDefinition::P1080, (1920, 1080), 2_550),
        ] {
            let terms = Terms::webcam(webcam(definition), &open);
            assert_eq!(size(&terms, FULL), box_);
            assert_eq!(terms.version(FULL).target_kbps(), kbps);
            assert_eq!(terms.version(FULL).aim.frame_rate, 30);
            assert_eq!(size(&terms, LIGHT), (640, 360));
            let light = terms.version(LIGHT);
            assert_eq!((light.target_kbps(), light.cap_kbps), (300, 500));
            assert_eq!(light.aim.frame_rate, 15);
        }
        let low = VideoLimits {
            webcam_definition: webcam(VideoDefinition::P480),
            webcam_bitrate: WebcamBitrate::new(500).unwrap(),
            ..open
        };
        let terms = Terms::webcam(webcam(VideoDefinition::P1080), &low);
        assert_eq!(size(&terms, FULL), (854, 480));
        assert_eq!(terms.version(FULL).target_kbps(), 500 * 85 / 100);
    }
}
