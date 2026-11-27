//! Trames Opus factices, vérifiables à l'arrivée : en-tête (marque,
//! émetteur, numéro, heure d'envoi) puis bourrage jusqu'à la taille d'une
//! vraie trame de 20 ms au débit du canal.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use disvoice_protocol::{Bitrate, UserId};

/// Marque des trames factices.
const MAGIC: [u8; 4] = *b"DVSY";

/// Taille de l'en-tête : marque, émetteur, numéro, heure d'envoi.
const HEADER_BYTES: usize = 4 + 8 + 8 + 8;

/// Taille d'une trame de 20 ms au débit `bitrate` (au moins l'en-tête).
pub(crate) fn frame_bytes(bitrate: Bitrate) -> usize {
    let bytes = usize::try_from(bitrate.kbps() * 20 / 8).unwrap_or(HEADER_BYTES);
    bytes.max(HEADER_BYTES)
}

/// En-tête lu dans une trame factice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    /// Émetteur déclaré.
    pub(crate) sender: u64,
    /// Numéro de la trame.
    pub(crate) sequence: u64,
    /// Heure d'envoi, en microsecondes depuis l'époque Unix.
    pub(crate) sent_at_us: u64,
}

/// Construit une trame factice de `size` octets.
pub(crate) fn encode(header: Header, size: usize) -> Vec<u8> {
    let mut payload = Vec::with_capacity(size.max(HEADER_BYTES));
    payload.extend_from_slice(&MAGIC);
    payload.extend_from_slice(&header.sender.to_be_bytes());
    payload.extend_from_slice(&header.sequence.to_be_bytes());
    payload.extend_from_slice(&header.sent_at_us.to_be_bytes());
    payload.resize(size.max(HEADER_BYTES), 0x5A);
    payload
}

/// Lit l'en-tête d'une trame factice ; `None` si ce n'en est pas une.
pub(crate) fn decode(payload: &[u8]) -> Option<Header> {
    let field = |start: usize| -> Option<u64> {
        let bytes: [u8; 8] = payload.get(start..start + 8)?.try_into().ok()?;
        Some(u64::from_be_bytes(bytes))
    };
    if payload.get(..4)? != MAGIC {
        return None;
    }
    Some(Header {
        sender: field(4)?,
        sequence: field(12)?,
        sent_at_us: field(20)?,
    })
}

/// Comptes de réception d'un locuteur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SpeakerStats {
    /// Trames reçues.
    pub(crate) frames: u64,
    /// Trames dont l'émetteur déclaré n'est pas le locuteur annoncé.
    pub(crate) misattributed: u64,
    /// Trames manquantes d'après les numéros (pertes ou désordre).
    pub(crate) missing: u64,
    /// Somme des délais d'acheminement, en microsecondes.
    pub(crate) delay_sum_us: u64,
    last_sequence: Option<u64>,
}

impl SpeakerStats {
    /// Délai moyen d'acheminement (même horloge : mesure locale seulement).
    pub(crate) fn mean_delay_ms(&self) -> Option<u64> {
        self.delay_sum_us
            .checked_div(self.frames)
            .map(|us| us / 1000)
    }
}

/// Heure courante en microsecondes depuis l'époque Unix (horloge commune
/// à l'émetteur et au récepteur quand ils tournent sur la même machine).
pub(crate) fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX)
        })
}

/// Comptes de réception, par locuteur.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    speakers: BTreeMap<UserId, SpeakerStats>,
}

impl Tally {
    /// Enregistre une trame reçue de `speaker` à l'instant `now_us`.
    pub(crate) fn record(&mut self, speaker: UserId, payload: &[u8], now_us: u64) {
        let stats = self.speakers.entry(speaker).or_default();
        stats.frames += 1;
        let Some(header) = decode(payload) else {
            stats.misattributed += 1;
            return;
        };
        if header.sender != speaker.get() {
            stats.misattributed += 1;
        }
        if let Some(last) = stats.last_sequence
            && header.sequence > last + 1
        {
            stats.missing += header.sequence - last - 1;
        }
        stats.last_sequence = Some(header.sequence.max(stats.last_sequence.unwrap_or(0)));
        stats.delay_sum_us += now_us.saturating_sub(header.sent_at_us);
    }

    /// Comptes par locuteur.
    pub(crate) fn speakers(&self) -> impl Iterator<Item = (&UserId, &SpeakerStats)> {
        self.speakers.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_matches_the_channel_bitrate() {
        assert_eq!(frame_bytes(Bitrate::from_kbps(64).unwrap()), 160);
        assert_eq!(frame_bytes(Bitrate::from_kbps(128).unwrap()), 320);
    }

    #[test]
    fn header_round_trips() {
        let header = Header {
            sender: 7,
            sequence: 42,
            sent_at_us: 1_000,
        };
        let payload = encode(header, 160);
        assert_eq!(payload.len(), 160);
        assert_eq!(decode(&payload), Some(header));
        assert_eq!(decode(b"autre chose"), None);
    }

    #[test]
    fn tally_counts_gaps_and_misattribution() {
        let alice = UserId::new(7).unwrap();
        let frame = |sender, sequence| {
            encode(
                Header {
                    sender,
                    sequence,
                    sent_at_us: 100_000,
                },
                64,
            )
        };
        let mut tally = Tally::default();
        tally.record(alice, &frame(7, 0), 110_000);
        tally.record(alice, &frame(7, 3), 130_000);
        tally.record(alice, &frame(8, 4), 130_000);
        let (_, stats) = tally.speakers().next().unwrap();
        assert_eq!(stats.frames, 3);
        assert_eq!(stats.missing, 2);
        assert_eq!(stats.misattributed, 1);
        assert_eq!(stats.mean_delay_ms(), Some(23));
    }
}
