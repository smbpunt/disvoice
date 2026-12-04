//! Son du partage, en fonctions pures : format reçu de ScreenCaptureKit
//! (flottants 32 bits, canaux séparés ou entrelacés) → stéréo entrelacé à
//! 48 kHz, sans allocation (appelé depuis le rappel du son).

/// `lpcm`.
const LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");

/// `kAudioFormatFlagIsFloat`.
const FLAG_FLOAT: u32 = 1;

/// `kAudioFormatFlagIsNonInterleaved`.
const FLAG_NON_INTERLEAVED: u32 = 1 << 5;

/// Fréquence demandée à ScreenCaptureKit et attendue par la chaîne.
pub(crate) const SAMPLE_RATE: f64 = 48_000.0;

/// Plus de canaux que cela : format refusé.
pub(crate) const MAX_CHANNELS: u32 = 8;

/// Disposition des échantillons reçus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    /// Un tampon par canal.
    Planar { channels: u32 },
    /// Un seul tampon, canaux entrelacés.
    Interleaved { channels: u32 },
}

/// Champs utiles de la description du format reçu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Format {
    pub(crate) sample_rate: f64,
    pub(crate) format_id: u32,
    pub(crate) flags: u32,
    pub(crate) bits_per_channel: u32,
    pub(crate) channels: u32,
}

/// Disposition d'un format accepté (PCM flottant 32 bits à 48 kHz, 1 à
/// [`MAX_CHANNELS`] canaux) ; `None` pour tout autre format.
pub(crate) fn layout(format: Format) -> Option<Layout> {
    let accepted = format.format_id == LINEAR_PCM
        && format.flags & FLAG_FLOAT != 0
        && format.bits_per_channel == 32
        && format.sample_rate == SAMPLE_RATE
        && (1..=MAX_CHANNELS).contains(&format.channels);
    if !accepted {
        return None;
    }
    let channels = format.channels;
    Some(if format.flags & FLAG_NON_INTERLEAVED != 0 {
        Layout::Planar { channels }
    } else {
        Layout::Interleaved { channels }
    })
}

/// Nombre d'images (instants) lisibles dans `buffers` selon `layout`.
pub(crate) fn frames(layout: Layout, buffers: &[&[f32]]) -> usize {
    match layout {
        Layout::Planar { .. } => buffers.iter().take(2).map(|b| b.len()).min().unwrap_or(0),
        Layout::Interleaved { channels } => {
            buffers.first().map_or(0, |b| b.len() / channels as usize)
        }
    }
}

/// Écrit dans `out` (paires gauche, droite) les images de `buffers` à
/// partir de `start` ; rend le nombre d'images écrites. Un son mono est
/// copié sur les deux côtés ; au-delà de deux canaux, seuls les deux
/// premiers sont gardés.
pub(crate) fn fill_stereo(
    layout: Layout,
    buffers: &[&[f32]],
    start: usize,
    out: &mut [f32],
) -> usize {
    let count = frames(layout, buffers)
        .saturating_sub(start)
        .min(out.len() / 2);
    for (offset, pair) in out
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .take(count)
        .enumerate()
    {
        let frame = start + offset;
        let (left, right) = match layout {
            Layout::Planar { .. } => {
                let left = buffers[0][frame];
                (left, buffers.get(1).map_or(left, |right| right[frame]))
            }
            Layout::Interleaved { channels } => {
                let base = frame * channels as usize;
                let left = buffers[0][base];
                (
                    left,
                    if channels > 1 {
                        buffers[0][base + 1]
                    } else {
                        left
                    },
                )
            }
        };
        pair[0] = left;
        pair[1] = right;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(flags: u32, channels: u32) -> Format {
        Format {
            sample_rate: 48_000.0,
            format_id: LINEAR_PCM,
            flags,
            bits_per_channel: 32,
            channels,
        }
    }

    #[test]
    fn only_float_pcm_at_48_khz_is_accepted() {
        // Ce que rend ScreenCaptureKit : flottants, canaux séparés, compacts.
        assert_eq!(
            layout(format(0x29, 2)),
            Some(Layout::Planar { channels: 2 })
        );
        assert_eq!(
            layout(format(FLAG_FLOAT, 1)),
            Some(Layout::Interleaved { channels: 1 })
        );
        assert_eq!(layout(format(0, 2)), None, "entiers");
        assert_eq!(layout(format(FLAG_FLOAT, 0)), None);
        assert_eq!(layout(format(FLAG_FLOAT, 9)), None);
        let mut other = format(FLAG_FLOAT, 2);
        other.sample_rate = 44_100.0;
        assert_eq!(layout(other), None);
        other = format(FLAG_FLOAT, 2);
        other.bits_per_channel = 16;
        assert_eq!(layout(other), None);
        other = format(FLAG_FLOAT, 2);
        other.format_id = u32::from_be_bytes(*b"aac ");
        assert_eq!(layout(other), None);
    }

    #[test]
    fn planar_channels_are_interleaved_in_chunks() {
        let left = [0.1, 0.2, 0.3];
        let right = [-0.1, -0.2, -0.3];
        let planar = Layout::Planar { channels: 2 };
        let mut out = [0.0; 4];
        assert_eq!(fill_stereo(planar, &[&left, &right], 0, &mut out), 2);
        assert_eq!(out, [0.1, -0.1, 0.2, -0.2]);
        assert_eq!(fill_stereo(planar, &[&left, &right], 2, &mut out), 1);
        assert_eq!(out[..2], [0.3, -0.3]);
        assert_eq!(fill_stereo(planar, &[&left, &right], 3, &mut out), 0);
    }

    #[test]
    fn mono_and_surround_become_stereo() {
        let mut out = [0.0; 4];
        let mono = Layout::Planar { channels: 1 };
        assert_eq!(fill_stereo(mono, &[&[0.5, 0.25]], 0, &mut out), 2);
        assert_eq!(out, [0.5, 0.5, 0.25, 0.25]);
        // 5.1 entrelacé : gauche et droite seulement.
        let surround = Layout::Interleaved { channels: 6 };
        let samples = [
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
        ];
        assert_eq!(frames(surround, &[&samples]), 2);
        assert_eq!(fill_stereo(surround, &[&samples], 0, &mut out), 2);
        assert_eq!(out, [1.0, 2.0, 7.0, 8.0]);
        let interleaved_mono = Layout::Interleaved { channels: 1 };
        assert_eq!(fill_stereo(interleaved_mono, &[&[0.75]], 0, &mut out), 1);
        assert_eq!(out[..2], [0.75, 0.75]);
        // Canaux séparés de longueurs différentes : la plus courte compte.
        let planar = Layout::Planar { channels: 2 };
        assert_eq!(frames(planar, &[&[0.0; 3], &[0.0; 2]]), 2);
        assert_eq!(frames(planar, &[]), 0);
    }
}
