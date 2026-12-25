//! Interface sound played outside voice (F115): when the audio chain is not
//! running, the mention sound opens the single chosen output, for the time
//! needed to play it, then closes it again. No microphone is opened.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::call_length::CallLength;
use super::cue::{CUE_SAMPLES, CueKind, waveform};
use super::device::{Devices, PlaybackLink};
use super::resample::Resampler;
use super::settings::{CueVolume, DeviceChoice};
use super::{AudioError, SAMPLE_RATE};

/// Margin after the end of the sound before closing the output: the speaker
/// callback has time to drain its buffer.
const TAIL: Duration = Duration::from_millis(150);

/// Opens the `output` output and drops the `kind` sound at `volume` into it. The
/// output stays open as long as the returned link lives.
pub(crate) fn queue_alone(
    devices: &Devices,
    output: &DeviceChoice,
    volume: CueVolume,
    kind: CueKind,
) -> Result<PlaybackLink, AudioError> {
    // The voice may be starting on this same output: its calls are its own.
    let mut link = devices.outputs.open_output(output, CallLength::Unchanged)?;
    let factor = volume.factor();
    let scaled: Vec<f32> = waveform(kind)
        .iter()
        .map(|sample| sample * factor)
        .collect();
    let mut samples = Vec::with_capacity(scaled.len());
    Resampler::new(SAMPLE_RATE, link.sample_rate).process(&scaled, &mut samples);
    for sample in samples {
        // Mono sound, the same on both channels. 200 ms buffer for a
        // 155 ms sound: it is never full.
        if link.producer.push([sample, sample]).is_err() {
            break;
        }
    }
    Ok(link)
}

/// Interface sounds outside voice, one at a time: a sound requested
/// while another plays is dropped, so that several mentions
/// in a row do not each reopen the output.
#[derive(Debug, Default)]
pub(crate) struct LoneCue {
    /// A sound plays: the output is open for it.
    playing: Arc<AtomicBool>,
}

impl LoneCue {
    /// Plays the whole sound outside async tasks, then closes the
    /// output; `false` if another is already playing (nothing is opened). A
    /// failure (absent output) has no consequence.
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
                Err(error) => tracing::debug!("interface sound outside voice: {error}"),
            }
        });
        true
    }
}

/// Duration of an interface sound.
const CUE_LENGTH: Duration = Duration::from_millis(CUE_SAMPLES as u64 * 1000 / SAMPLE_RATE as u64);

/// Space taken by the current sound, returned at its end, failure included.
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

    /// F115: outside voice, the mention sound plays alone, at its volume, on
    /// the chosen output, without opening a microphone.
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
        let Ok(FakeStream::Output {
            device,
            mut source,
            calls,
        }) = streams.try_recv()
        else {
            panic!("output expected");
        };
        assert_eq!(device, "casque");
        assert_eq!(calls, CallLength::Unchanged);
        let mut played = vec![0.0_f32; CUE_SAMPLES * 2];
        source.fill(&mut played, |sample| sample);
        let expected = waveform(CueKind::Mention);
        for (frame, sample) in played.as_chunks::<2>().0.iter().zip(expected.iter()) {
            assert!((frame[0] - sample * 0.5).abs() < 1e-6);
            assert_eq!(frame[0], frame[1]);
        }
        assert!(streams.try_recv().is_err(), "no other stream open");
        drop(link);
        let missing = DeviceChoice::Device("fake:absent".into());
        assert!(queue_alone(&devices, &missing, volume, CueKind::Mention).is_err());
    }

    /// F115: mentions arriving while a sound plays open nothing;
    /// once the sound is over, the next one replays.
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
        assert!(streams.try_recv().is_err(), "a single output");
        let deadline = std::time::Instant::now() + wait * 4;
        while !play() {
            assert!(std::time::Instant::now() < deadline, "sound never finished");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(streams.recv_timeout(wait).is_ok(), "sortie rouverte");
    }
}
