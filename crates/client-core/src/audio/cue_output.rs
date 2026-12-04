//! Son d'interface joué hors du vocal (F115) : quand la chaîne audio ne
//! tourne pas, le son de mention ouvre la seule sortie choisie, le temps
//! de le jouer, puis la referme. Aucun micro n'est ouvert.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::cue::{CUE_SAMPLES, CueKind, waveform};
use super::device::{Devices, PlaybackLink};
use super::resample::Resampler;
use super::settings::{CueVolume, DeviceChoice};
use super::{AudioError, SAMPLE_RATE};

/// Marge après la fin du son avant de refermer la sortie : le rappel du
/// haut-parleur a le temps de vider son tampon.
const TAIL: Duration = Duration::from_millis(150);

/// Ouvre la sortie `output` et y dépose le son `kind` à `volume`. La
/// sortie reste ouverte tant que le lien rendu vit.
pub(crate) fn queue_alone(
    devices: &Devices,
    output: &DeviceChoice,
    volume: CueVolume,
    kind: CueKind,
) -> Result<PlaybackLink, AudioError> {
    let mut link = devices.outputs.open_output(output)?;
    let factor = volume.factor();
    let scaled: Vec<f32> = waveform(kind)
        .iter()
        .map(|sample| sample * factor)
        .collect();
    let mut samples = Vec::with_capacity(scaled.len());
    Resampler::new(SAMPLE_RATE, link.sample_rate).process(&scaled, &mut samples);
    for sample in samples {
        // Son mono, le même sur les deux voies. Tampon de 200 ms pour un
        // son de 155 ms : il n'est jamais plein.
        if link.producer.push([sample, sample]).is_err() {
            break;
        }
    }
    Ok(link)
}

/// Sons d'interface hors du vocal, un seul à la fois : un son demandé
/// pendant qu'un autre joue est abandonné, pour que plusieurs mentions
/// d'affilée ne rouvrent pas la sortie chacune.
#[derive(Debug, Default)]
pub(crate) struct LoneCue {
    /// Un son joue : la sortie est ouverte pour lui.
    playing: Arc<AtomicBool>,
}

impl LoneCue {
    /// Joue le son en entier hors des tâches asynchrones, puis referme la
    /// sortie ; `false` si un autre joue déjà (rien n'est ouvert). Un
    /// échec (sortie absente) est sans conséquence.
    pub(crate) fn play(
        &self,
        devices: Arc<Devices>,
        output: DeviceChoice,
        volume: CueVolume,
        kind: CueKind,
    ) -> bool {
        if self.playing.swap(true, Ordering::AcqRel) {
            return false;
        }
        let playing = Playing(Arc::clone(&self.playing));
        tokio::task::spawn_blocking(move || {
            let _playing = playing;
            match queue_alone(&devices, &output, volume, kind) {
                Ok(link) => {
                    std::thread::sleep(CUE_LENGTH + TAIL);
                    drop(link);
                }
                Err(error) => tracing::debug!("son d'interface hors du vocal : {error}"),
            }
        });
        true
    }
}

/// Durée d'un son d'interface.
const CUE_LENGTH: Duration = Duration::from_millis(CUE_SAMPLES as u64 * 1000 / SAMPLE_RATE as u64);

/// Place prise par le son en cours, rendue à sa fin, échec compris.
struct Playing(Arc<AtomicBool>);

impl Drop for Playing {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::fake_device::{FakeDevices, FakeStream};

    /// F115 : hors du vocal, le son de mention sort seul, à son volume, sur
    /// la sortie choisie, sans ouvrir de micro.
    #[test]
    fn the_mention_cue_is_played_on_the_output_alone() {
        let (fake, streams) = FakeDevices::new(&["casque"], 48_000, 2);
        let devices = Devices {
            inputs: Box::new(fake.clone()),
            outputs: Box::new(fake),
        };
        let volume = CueVolume::from_percent(50).unwrap();
        let link = queue_alone(
            &devices,
            &DeviceChoice::SystemDefault,
            volume,
            CueKind::Mention,
        )
        .unwrap();
        let Ok(FakeStream::Output { device, mut source }) = streams.try_recv() else {
            panic!("sortie attendue");
        };
        assert_eq!(device, "casque");
        let mut played = vec![0.0_f32; CUE_SAMPLES * 2];
        source.fill(&mut played, |sample| sample);
        let expected = waveform(CueKind::Mention);
        for (frame, sample) in played.as_chunks::<2>().0.iter().zip(expected.iter()) {
            assert!((frame[0] - sample * 0.5).abs() < 1e-6);
            assert_eq!(frame[0], frame[1]);
        }
        assert!(streams.try_recv().is_err(), "aucun autre flux ouvert");
        drop(link);
        let missing = DeviceChoice::Device("fake:absent".into());
        assert!(queue_alone(&devices, &missing, volume, CueKind::Mention).is_err());
    }

    /// F115 : des mentions arrivées pendant qu'un son joue n'ouvrent rien ;
    /// une fois le son fini, la suivante rejoue.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn one_cue_at_a_time_out_of_voice() {
        let (fake, streams) = FakeDevices::new(&["casque"], 48_000, 2);
        let devices = Arc::new(Devices {
            inputs: Box::new(fake.clone()),
            outputs: Box::new(fake),
        });
        let volume = CueVolume::from_percent(50).unwrap();
        let lone = LoneCue::default();
        let play = || {
            lone.play(
                Arc::clone(&devices),
                DeviceChoice::SystemDefault,
                volume,
                CueKind::Mention,
            )
        };
        assert!(play());
        assert!(!play());
        assert!(!play());
        let wait = CUE_LENGTH + TAIL;
        assert!(streams.recv_timeout(wait).is_ok(), "sortie ouverte");
        assert!(streams.try_recv().is_err(), "une seule sortie");
        let deadline = std::time::Instant::now() + wait * 4;
        while !play() {
            assert!(std::time::Instant::now() < deadline, "son jamais fini");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(streams.recv_timeout(wait).is_ok(), "sortie rouverte");
    }
}
