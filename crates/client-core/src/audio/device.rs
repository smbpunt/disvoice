//! Frontière avec les périphériques audio (F22) : traits d'ouverture,
//! implémentés par cpal et par les périphériques de test, et tampons
//! circulaires sans verrou entre les rappels temps réel et le thread de
//! traitement.
//!
//! Côté rappel temps réel, [`CaptureSink::write`] et [`PlaybackSource::fill`]
//! n'allouent pas et ne prennent aucun verrou : conversion d'échantillons,
//! passage en mono (micro) ou répartition d'une image stéréo sur les canaux
//! (haut-parleur), puis `push`/`pop` sans attente dans le tampon. Le
//! changement de fréquence se fait côté thread de traitement.
//!
//! La lecture est stéréo (son d'un partage d'écran, F123) : le tampon du
//! haut-parleur porte des images `[gauche, droite]`, écrites d'un bloc, pour
//! que le rappel ne lise jamais une moitié d'image.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};

use super::AudioError;
use super::settings::DeviceChoice;

/// Durée audio que peut contenir un tampon circulaire, en ms.
const RING_MS: u32 = 200;

/// Périphérique audio proposé à l'utilisateur (F22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Identifiant stable, à garder dans [`DeviceChoice::Device`].
    pub id: String,
    /// Nom lisible.
    pub name: String,
}

/// Périphériques d'entrée.
pub(crate) trait InputDevices: Send + Sync {
    /// Périphériques d'entrée disponibles.
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Ouvre et démarre la capture sur un périphérique.
    fn open_input(&self, choice: &DeviceChoice) -> Result<CaptureLink, AudioError>;
}

/// Périphériques de sortie.
pub(crate) trait OutputDevices: Send + Sync {
    /// Périphériques de sortie disponibles.
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Ouvre et démarre la lecture sur un périphérique.
    fn open_output(&self, choice: &DeviceChoice) -> Result<PlaybackLink, AudioError>;
}

/// Périphériques d'entrée et de sortie du moteur.
pub(crate) struct Devices {
    pub(crate) inputs: Box<dyn InputDevices>,
    pub(crate) outputs: Box<dyn OutputDevices>,
}

/// Flux ouvert ; le lâcher arrête le périphérique.
pub(crate) type StreamGuard = Box<dyn Send>;

/// Extrémité temps réel de la capture : rappel du micro.
pub(crate) struct CaptureSink {
    producer: Producer<f32>,
    channels: usize,
}

impl CaptureSink {
    /// Écrit des échantillons entrelacés, passés en mono. Si le thread de
    /// traitement ne suit plus, l'excédent est perdu.
    pub(crate) fn write<T: Copy>(&mut self, data: &[T], to_f32: fn(T) -> f32) {
        for frame in data.chunks_exact(self.channels) {
            let sum: f32 = frame.iter().map(|&sample| to_f32(sample)).sum();
            if self.producer.push(sum / self.channels as f32).is_err() {
                return;
            }
        }
    }
}

/// Extrémité « traitement » de la capture.
pub(crate) struct CaptureLink {
    pub(crate) consumer: Consumer<f32>,
    pub(crate) sample_rate: u32,
    _stream: StreamGuard,
}

/// Tampon de capture pour un périphérique à `sample_rate` Hz et `channels`
/// canaux ; `stream` est gardé ouvert tant que le lien vit.
pub(crate) fn capture_ring(
    sample_rate: u32,
    channels: u16,
) -> (CaptureSink, impl FnOnce(StreamGuard) -> CaptureLink) {
    let (producer, consumer) = RingBuffer::new(ring_capacity(sample_rate));
    let sink = CaptureSink {
        producer,
        channels: usize::from(channels.max(1)),
    };
    let link = move |stream| CaptureLink {
        consumer,
        sample_rate,
        _stream: stream,
    };
    (sink, link)
}

/// Image stéréo jouée : gauche, droite.
pub(crate) type StereoSample = [f32; 2];

/// Extrémité temps réel de la lecture : rappel du haut-parleur.
pub(crate) struct PlaybackSource {
    consumer: Consumer<StereoSample>,
    channels: usize,
    /// Plus grand appel vu, partagé avec [`PlaybackLink::period`].
    period: Arc<AtomicUsize>,
}

impl PlaybackSource {
    /// Remplit un tampon entrelacé : un périphérique mono reçoit la moyenne
    /// des deux canaux, un périphérique stéréo ou plus reçoit gauche et
    /// droite sur ses deux premiers canaux et la moyenne sur les autres ; du
    /// silence si le thread de traitement est en retard.
    pub(crate) fn fill<T: Copy>(&mut self, data: &mut [T], from_f32: fn(f32) -> T) {
        // Opération atomique sans attente : permise dans le rappel.
        self.period
            .fetch_max(data.len() / self.channels, Ordering::Relaxed);
        for frame in data.chunks_exact_mut(self.channels) {
            let [left, right] = self.consumer.pop().unwrap_or([0.0; 2]);
            let middle = from_f32((left + right) * 0.5);
            match frame {
                [only] => *only = middle,
                [first, second, rest @ ..] => {
                    *first = from_f32(left);
                    *second = from_f32(right);
                    rest.fill(middle);
                }
                [] => {}
            }
        }
    }
}

/// Extrémité « traitement » de la lecture.
pub(crate) struct PlaybackLink {
    pub(crate) producer: Producer<StereoSample>,
    pub(crate) sample_rate: u32,
    period: Arc<AtomicUsize>,
    _stream: StreamGuard,
}

impl PlaybackLink {
    /// Images stéréo en attente de lecture.
    pub(crate) fn queued(&self) -> usize {
        self.producer.buffer().capacity() - self.producer.slots()
    }

    /// Plus grand nombre d'échantillons (par canal) demandés d'un coup par
    /// le rappel du haut-parleur ; 0 avant le premier appel.
    pub(crate) fn period(&self) -> usize {
        self.period.load(Ordering::Relaxed)
    }
}

/// Tampon de lecture pour un périphérique à `sample_rate` Hz et `channels`
/// canaux.
pub(crate) fn playback_ring(
    sample_rate: u32,
    channels: u16,
) -> (PlaybackSource, impl FnOnce(StreamGuard) -> PlaybackLink) {
    let (producer, consumer) = RingBuffer::<StereoSample>::new(ring_capacity(sample_rate));
    let period = Arc::new(AtomicUsize::new(0));
    let source = PlaybackSource {
        consumer,
        channels: usize::from(channels.max(1)),
        period: Arc::clone(&period),
    };
    let link = move |stream| PlaybackLink {
        producer,
        sample_rate,
        period,
        _stream: stream,
    };
    (source, link)
}

fn ring_capacity(sample_rate: u32) -> usize {
    (sample_rate as usize * RING_MS as usize / 1000).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(sample: f32) -> f32 {
        sample
    }

    #[test]
    fn capture_is_mixed_down_to_mono() {
        let (mut sink, link) = capture_ring(48_000, 2);
        let mut link = link(Box::new(()));
        sink.write(&[0.2f32, 0.4, 1.0, -1.0, 0.5], identity);
        assert!((link.consumer.pop().unwrap() - 0.3).abs() < 1e-6);
        assert_eq!(link.consumer.pop(), Ok(0.0));
        // La trame incomplète est ignorée.
        assert!(link.consumer.pop().is_err());

        let (mut sink, link) = capture_ring(16_000, 1);
        let mut link = link(Box::new(()));
        sink.write(&[i16::MAX, i16::MIN], |sample| f32::from(sample) / 32_768.0);
        assert!((link.consumer.pop().unwrap() - 1.0).abs() < 1e-3);
        assert_eq!(link.consumer.pop(), Ok(-1.0));
    }

    #[test]
    fn a_full_ring_drops_samples_instead_of_blocking() {
        let (mut sink, link) = capture_ring(1_000, 1);
        let link = link(Box::new(()));
        sink.write(&[0.5f32; 1_000], identity);
        assert_eq!(link.consumer.slots(), 200);
    }

    #[test]
    fn stereo_is_spread_over_the_device_channels_with_silence_on_underrun() {
        let (mut source, link) = playback_ring(48_000, 2);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.5]).unwrap();
        assert_eq!(link.queued(), 1);
        let mut out = [9i16; 4];
        source.fill(&mut out, |sample| (sample * 32_767.0) as i16);
        assert_eq!(out, [8_191, 16_383, 0, 0]);
        assert_eq!(link.queued(), 0);
        // Le plus gros appel du rappel est retenu, par canal.
        assert_eq!(link.period(), 2);
        source.fill(&mut [0i16; 2], |sample| sample as i16);
        assert_eq!(link.period(), 2);

        // Mono : la moyenne ; au-delà de deux canaux, la moyenne aussi.
        let (mut mono, link) = playback_ring(48_000, 1);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.75]).unwrap();
        let mut out = [0.0f32; 1];
        mono.fill(&mut out, identity);
        assert_eq!(out, [0.5]);
        let (mut surround, link) = playback_ring(48_000, 4);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.75]).unwrap();
        let mut out = [0.0f32; 4];
        surround.fill(&mut out, identity);
        assert_eq!(out, [0.25, 0.75, 0.5, 0.5]);
    }
}
