//! Bilans des sessions `screen` synthétiques : ce qu'un partageur a
//! envoyé, ce qu'un spectateur a reçu (logique pure).

use std::time::{Duration, Instant};

use crate::synthetic;

/// Bilan d'un partageur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SharerReport {
    /// Images envoyées.
    pub(crate) frames: u64,
    /// Images clés envoyées.
    pub(crate) keyframes: u64,
    /// Demandes d'image clé reçues du serveur.
    pub(crate) keyframe_requests: u64,
    /// Octets d'image envoyés.
    pub(crate) bytes: u64,
}

/// Bilan d'un spectateur.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewerReport {
    /// Délai entre l'ouverture de la session (juste après `watch_share`)
    /// et la première image.
    pub(crate) first_frame: Option<Duration>,
    /// La première image était une image clé.
    pub(crate) first_is_keyframe: bool,
    /// Images reçues.
    pub(crate) frames: u64,
    /// Images manquantes d'après les numéros, depuis la première reçue.
    pub(crate) lost: u64,
    /// Octets d'image reçus.
    pub(crate) bytes: u64,
    /// Temps entre la première et la dernière image reçue.
    pub(crate) active: Duration,
    /// Délais d'acheminement des images (même horloge), en microsecondes.
    pub(crate) delays_us: Vec<u64>,
    /// Trames de son du partage reçues.
    pub(crate) audio_frames: u64,
    last_sequence: Option<u64>,
    first_at: Option<Instant>,
}

impl ViewerReport {
    /// Enregistre une image reçue à `at` (`now_us` : même instant, horloge
    /// murale) ; `opened` : ouverture de la session.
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

/// Bilan d'une session `screen`.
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
