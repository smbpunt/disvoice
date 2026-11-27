//! Thread de traitement : relie les tampons circulaires des périphériques
//! aux chaînes d'émission et de réception, applique les réglages reçus par
//! messages et publie niveau du micro et état de parole. Il n'est pas temps
//! réel : il peut allouer (trames Opus) et tourne par petites étapes. Il
//! n'ouvre aucun périphérique (appel lent) : il reçoit des flux déjà ouverts.

use std::collections::BTreeMap;
use std::time::Duration;

use disvoice_protocol::{Bitrate, SpeakingState, UserId};
use tokio::sync::{mpsc, watch};

use super::capture::{BlockOutput, CapturePipeline};
use super::clock::Clock;
use super::device::{CaptureLink, PlaybackLink};
use super::level::Level;
use super::playback::PlaybackPipeline;
use super::resample::Resampler;
use super::settings::{AudioSettings, MicGain, MuteState, Toggle, UserVolume, VoiceThreshold};
use super::{AudioError, BLOCK_SAMPLES, IncomingFrame, OutgoingFrame, SAMPLE_RATE};

/// Pause entre deux étapes.
const POLL: Duration = Duration::from_millis(2);

/// Audio gardé d'avance pour le haut-parleur, en ms, au-delà du plus gros
/// appel de son rappel : couvre le rythme de ce thread ([`POLL`]) et ses
/// retards. Plus d'avance retarderait la voix d'autant (délai bouche-oreille).
const OUTPUT_MARGIN_MS: u32 = 10;

/// Ordre du moteur au thread de traitement.
pub(crate) enum Command {
    Gain(MicGain),
    Threshold(VoiceThreshold),
    NoiseSuppression(Toggle),
    EchoCancellation(Toggle),
    Mute(MuteState),
    UserVolume(UserId, UserVolume),
    /// Tous les volumes, remplacés d'un coup.
    Volumes(BTreeMap<UserId, UserVolume>),
    Bitrate(Bitrate),
    /// Nouveau micro, déjà ouvert : l'ancien est fermé.
    Input(CaptureLink),
    /// Nouveau haut-parleur, déjà ouvert : l'ancien est fermé.
    Output(PlaybackLink),
    Stop,
}

/// Suite d'une étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Stop,
}

/// Canaux vers le moteur et le transport.
pub(crate) struct WorkerLinks {
    pub(crate) commands: mpsc::UnboundedReceiver<Command>,
    pub(crate) incoming: mpsc::Receiver<IncomingFrame>,
    pub(crate) outgoing: mpsc::Sender<OutgoingFrame>,
    pub(crate) level: watch::Sender<Level>,
    pub(crate) speaking: watch::Sender<SpeakingState>,
}

/// Micro ouvert : échantillons à la fréquence du périphérique, convertis à
/// 48 kHz puis découpés en blocs de 10 ms.
struct InputPath {
    link: CaptureLink,
    resampler: Resampler,
    raw: Vec<f32>,
    pending: Vec<f32>,
}

impl InputPath {
    fn new(link: CaptureLink) -> Self {
        Self {
            resampler: Resampler::new(link.sample_rate, SAMPLE_RATE),
            link,
            raw: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// Lit tout ce que le rappel du micro a écrit.
    fn read(&mut self) {
        while let Ok(sample) = self.link.consumer.pop() {
            self.raw.push(sample);
        }
        self.resampler.process(&self.raw, &mut self.pending);
        self.raw.clear();
    }

    fn next_block(&mut self) -> Option<[f32; BLOCK_SAMPLES]> {
        let chunk = self.pending.get(..BLOCK_SAMPLES)?;
        let mut block = [0.0; BLOCK_SAMPLES];
        block.copy_from_slice(chunk);
        self.pending.drain(..BLOCK_SAMPLES);
        Some(block)
    }
}

/// Haut-parleur ouvert : trames de 48 kHz converties à sa fréquence.
struct OutputPath {
    link: PlaybackLink,
    resampler: Resampler,
    converted: Vec<f32>,
    margin: usize,
}

impl OutputPath {
    fn new(link: PlaybackLink) -> Self {
        Self {
            resampler: Resampler::new(SAMPLE_RATE, link.sample_rate),
            margin: (link.sample_rate * OUTPUT_MARGIN_MS / 1000) as usize,
            link,
            converted: Vec::new(),
        }
    }

    /// Le haut-parleur doit toujours trouver de quoi remplir son prochain
    /// appel, mais pas davantage : chaque échantillon d'avance est du délai.
    fn needs_more(&self) -> bool {
        self.link.queued() < self.link.period() + self.margin
    }

    fn write(&mut self, frame: &[f32]) {
        self.resampler.process(frame, &mut self.converted);
        for sample in self.converted.drain(..) {
            if self.link.producer.push(sample).is_err() {
                break;
            }
        }
    }
}

/// État du thread de traitement.
pub(crate) struct Worker {
    capture: CapturePipeline,
    playback: PlaybackPipeline,
    input: InputPath,
    output: OutputPath,
    clock: Box<dyn Clock>,
    links: WorkerLinks,
}

impl Worker {
    /// Prépare les chaînes sur des périphériques déjà ouverts.
    pub(crate) fn new(
        settings: &AudioSettings,
        bitrate: Bitrate,
        (input, output): (CaptureLink, PlaybackLink),
        clock: Box<dyn Clock>,
        links: WorkerLinks,
    ) -> Result<Self, AudioError> {
        Ok(Self {
            capture: CapturePipeline::new(settings, bitrate)?,
            playback: PlaybackPipeline::new(settings.user_volumes.clone(), settings.mute),
            input: InputPath::new(input),
            output: OutputPath::new(output),
            clock,
            links,
        })
    }

    /// Boucle jusqu'à l'arrêt du moteur.
    pub(crate) fn run(mut self) {
        while self.step() == Flow::Continue {
            std::thread::sleep(POLL);
        }
    }

    /// Une étape : commandes, trames reçues, lecture, puis capture (la
    /// référence de l'écho précède le micro qui l'entend).
    pub(crate) fn step(&mut self) -> Flow {
        if self.handle_commands() == Flow::Stop {
            return Flow::Stop;
        }
        let now = self.clock.now();
        while let Ok(frame) = self.links.incoming.try_recv() {
            if let Err(error) = self.playback.push(frame, now) {
                tracing::warn!("réception de la voix : {error}");
            }
        }
        self.play(now);
        self.capture();
        Flow::Continue
    }

    fn handle_commands(&mut self) -> Flow {
        loop {
            match self.links.commands.try_recv() {
                Ok(Command::Stop) | Err(mpsc::error::TryRecvError::Disconnected) => {
                    return Flow::Stop;
                }
                Ok(command) => self.apply(command),
                Err(mpsc::error::TryRecvError::Empty) => return Flow::Continue,
            }
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Gain(gain) => self.capture.set_gain(gain),
            Command::Threshold(threshold) => self.capture.set_threshold(threshold),
            Command::NoiseSuppression(toggle) => self.capture.set_noise_suppression(toggle),
            Command::EchoCancellation(toggle) => self.capture.set_echo_cancellation(toggle),
            Command::Mute(mute) => {
                self.playback.set_mute(mute);
                if let Some(state) = self.capture.set_mute(mute) {
                    self.links.speaking.send_replace(state);
                }
            }
            Command::UserVolume(user, volume) => self.playback.set_volume(user, volume),
            Command::Volumes(volumes) => self.playback.set_volumes(volumes),
            Command::Bitrate(bitrate) => {
                if let Err(error) = self.capture.set_bitrate(bitrate) {
                    tracing::warn!("débit de l'encodeur : {error}");
                }
            }
            Command::Input(link) => self.input = InputPath::new(link),
            Command::Output(link) => self.output = OutputPath::new(link),
            Command::Stop => {}
        }
    }

    /// Garde le haut-parleur alimenté ; chaque trame jouée sert aussi de
    /// référence à l'annulation d'écho.
    fn play(&mut self, now: Duration) {
        while self.output.needs_more() {
            let mix = self.playback.mix(now);
            for half in mix.as_chunks::<BLOCK_SAMPLES>().0 {
                self.capture.render(half);
            }
            self.output.write(mix);
        }
    }

    fn capture(&mut self) {
        self.input.read();
        while let Some(block) = self.input.next_block() {
            let output = self.capture.process(block);
            self.publish(output);
        }
    }

    fn publish(&mut self, output: BlockOutput) {
        self.links.level.send_replace(output.level);
        if let Some(state) = output.speaking {
            self.links.speaking.send_replace(state);
        }
        if let Some(frame) = output.frame
            && let Err(mpsc::error::TrySendError::Full(_)) = self.links.outgoing.try_send(frame)
        {
            tracing::debug!("file d'envoi pleine : trame perdue");
        }
    }
}

#[cfg(test)]
mod tests;
