//! Share-out of the upstream link between what a session sends, pure logic:
//! one estimate for all, given in this order: sound of the share, its light
//! version, and the rest to its full version (F468). The light version is what
//! several viewers see at once, the full one is what can be blurred.

use disvoice_protocol::{VideoBitrate, VideoVersion, WantedVersions};

use super::{LIGHT_AIM, SHARE_AUDIO_KBPS, Smoothness, room_under};

/// Share of the bandwidth estimate left to the images: the estimate
/// also counts sound, RTP headers and retransmissions.
const ESTIMATE_SHARE_PERCENT: u32 = 85;

/// Bitrate looked for on the link to carry the light version of a share and
/// its sound, headers included, in kbit/s (T164).
const LIGHT_DESIRED_KBPS: u32 = 1_000;

/// Bandwidth estimate retained at most, in kbit/s (1 Gbit/s):
/// well beyond the highest server ceiling (20,000 kbit/s), it bounds
/// a value coming from the network before any computation.
pub(super) const MAX_ESTIMATE_KBPS: u32 = 1_000_000;

/// Bitrate left to the image of `version`, in kbit/s, on a link estimated at
/// `estimate_kbps`; `light_wanted`: someone receives the light version.
pub(crate) fn room(version: VideoVersion, estimate_kbps: u32, light_wanted: bool) -> u32 {
    let images = (estimate_kbps.min(MAX_ESTIMATE_KBPS) * ESTIMATE_SHARE_PERCENT / 100)
        .saturating_sub(SHARE_AUDIO_KBPS);
    match version {
        VideoVersion::Light => images,
        VideoVersion::Full if light_wanted => images.saturating_sub(LIGHT_AIM.bitrate_kbps),
        VideoVersion::Full => images,
    }
}

/// Bitrate the link must carry for these versions of a share to go out at
/// their target bitrate, in kbit/s; 0 when nobody watches it.
pub(crate) fn desired_kbps(
    smoothness: Smoothness,
    cap: VideoBitrate,
    versions: &WantedVersions,
) -> u32 {
    let desired = |version: &VideoVersion| match version {
        VideoVersion::Light => LIGHT_DESIRED_KBPS,
        // The estimate from which `Pacing::target` gives the full average
        // bitrate; the peaks may stay limited.
        VideoVersion::Full => {
            let target = smoothness.aim().bitrate_kbps;
            let sent = target.min(room_under(cap.kbps())) + SHARE_AUDIO_KBPS;
            (sent * 100).div_ceil(ESTIMATE_SHARE_PERCENT)
        }
    };
    versions.as_slice().iter().map(desired).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F468: the sound first, then the light version at its target, and the
    /// full version has what is left, down to nothing.
    #[test]
    fn the_light_version_is_served_before_the_full_one() {
        let (full, light) = (VideoVersion::Full, VideoVersion::Light);
        for estimate in [0, 100, 500, 1_000, 2_000, 6_000, 50_000, u32::MAX] {
            let images = room(full, estimate, false);
            assert_eq!(room(light, estimate, true), images);
            let left = room(full, estimate, true);
            assert_eq!(images - left, images.min(LIGHT_AIM.bitrate_kbps));
            let sent = images + SHARE_AUDIO_KBPS;
            assert!(images == 0 || sent <= estimate, "{estimate} kbit/s");
        }
        assert_eq!(room(full, 2_000, true), 2_000 * 85 / 100 - 128 - 800);
        assert_eq!(room(full, 1_000, true), 0);
    }
}
