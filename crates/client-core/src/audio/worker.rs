//! Thread de traitement : relie les tampons circulaires des périphériques
//! aux chaînes d'émission et de réception, applique les réglages reçus par
//! messages et publie niveau du micro et état de parole. Il n'est pas temps
//! réel : il peut allouer (trames Opus) et tourne par petites étapes. Il
//! n'ouvre aucun périphérique (appel lent) : il reçoit des flux déjà ouverts.
//!
//! Les sons d'interface (F58) et la relecture du test du micro (F127) sont
//! ajoutés ici au mixage, avant qu'il serve de référence à l'annulation
//! d'écho, et non dans le rappel du haut-parleur : celui-ci ne fait que lire
//! le tampon circulaire.
//!
//! La touche de push-to-talk (F102) est lue à chaque bloc dans un atomique
//! ([`KeyState`]), écrit par l'écoute du système, sans verrou.
//!
//! Le son du partage regardé (F123) est ajouté après la voix, en stéréo. Il
//! ne passe jamais par l'annulation d'écho ni par la réduction de bruit :
//! la trame jouée, ramenée en mono, sert seulement de référence à
//! l'annulation d'écho, pour que le micro d'un spectateur sur haut-parleurs
//! ne renvoie pas ce son dans le vocal.

use std::collections::BTreeMap;
use std::time::Duration;

use disvoice_protocol::{Bitrate, SpeakingState, UserId};
use tokio::sync::{mpsc, watch};

use super::capture::{BlockOutput, CapturePipeline};
use super::clock::Clock;
use super::codec::STEREO_FRAME_SAMPLES;
use super::cue::{CueKind, CuePlayer};
use super::device::{CaptureLink, PlaybackLink};
use super::gate::AdminMute;
use super::level::Level;
use super::mic_test::{MicTestAction, MicTestPhase};
use super::playback::PlaybackPipeline;
use super::resample::Resampler;
use super::settings::{
    Activation, AudioSettings, CueVolume, MicGain, MuteState, NoiseReduction, Toggle, UserVolume,
    VoiceThreshold,
};
use super::{
    AudioError, BLOCK_SAMPLES, FRAME_SAMPLES, IncomingFrame, NoiseStatus, OutgoingFrame,
    SAMPLE_RATE,
};
use crate::input::KeyState;

/// Pause entre deux étapes.
const POLL: Duration = Duration::from_millis(2);

/// Attente maximale de la fin d'un son avant l'arrêt : un haut-parleur qui
/// ne lit plus son tampon ne retient pas le thread.
const FINISH_LIMIT: Duration = Duration::from_secs(1);

/// Audio gardé d'avance pour le haut-parleur, en ms, au-delà du plus gros
/// appel de son rappel : couvre le rythme de ce thread ([`POLL`]) et ses
/// retards. Plus d'avance retarderait la voix d'autant (délai bouche-oreille).
const OUTPUT_MARGIN_MS: u32 = 10;

/// Ordre du moteur au thread de traitement.
pub(crate) enum Command {
    Gain(MicGain),
    Threshold(VoiceThreshold),
    NoiseReduction(NoiseReduction),
    EchoCancellation(Toggle),
    Mute(MuteState),
    /// Activation vocale ou push-to-talk (F99).
    Activation(Activation),
    /// Coupure du micro par un admin (F102).
    AdminMute(AdminMute),
    /// Test du micro (F127).
    MicTest(MicTestAction),
    UserVolume(UserId, UserVolume),
    /// Volume du partage regardé (F123).
    ShareVolume(UserVolume),
    /// Tous les volumes, remplacés d'un coup.
    Volumes(BTreeMap<UserId, UserVolume>),
    Bitrate(Bitrate),
    /// Nouveau micro, déjà ouvert : l'ancien est fermé.
    Input(CaptureLink),
    /// Nouveau haut-parleur, déjà ouvert : l'ancien est fermé.
    Output(PlaybackLink),
    /// Son d'interface à jouer localement (F58).
    Cue(CueKind),
    /// Case « Sons d'interface » (F60).
    CuesEnabled(Toggle),
    /// Volume des sons d'interface (F60).
    CueVolume(CueVolume),
    /// Arrêt dès que le son en cours est joué : plus rien n'est capté ni
    /// envoyé, plus aucune voix n'est jouée.
    Finish,
    /// Arrêt immédiat.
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
    /// Son du partage regardé, le partageur dans `user_id`.
    pub(crate) share: mpsc::Receiver<IncomingFrame>,
    pub(crate) outgoing: mpsc::Sender<OutgoingFrame>,
    pub(crate) level: watch::Sender<Level>,
    pub(crate) speaking: watch::Sender<SpeakingState>,
    /// Étape du test du micro (F127).
    pub(crate) mic_test: watch::Sender<MicTestPhase>,
    /// État de la réduction de bruit (F126).
    pub(crate) noise: watch::Sender<NoiseStatus>,
    /// Touche de push-to-talk, écrite par l'écoute du système.
    pub(crate) key: KeyState,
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

/// Haut-parleur ouvert : trames stéréo de 48 kHz converties à sa
/// fréquence, canal par canal.
struct OutputPath {
    link: PlaybackLink,
    resamplers: [Resampler; 2],
    /// Trame en cours, canal par canal.
    channels: [Vec<f32>; 2],
    converted: [Vec<f32>; 2],
    margin: usize,
}

impl OutputPath {
    fn new(link: PlaybackLink) -> Self {
        let resampler = Resampler::new(SAMPLE_RATE, link.sample_rate);
        Self {
            resamplers: [resampler.clone(), resampler],
            margin: (link.sample_rate * OUTPUT_MARGIN_MS / 1000) as usize,
            link,
            channels: [Vec::new(), Vec::new()],
            converted: [Vec::new(), Vec::new()],
        }
    }

    /// Le haut-parleur doit toujours trouver de quoi remplir son prochain
    /// appel, mais pas davantage : chaque échantillon d'avance est du délai.
    fn needs_more(&self) -> bool {
        self.link.queued() < self.link.period() + self.margin
    }

    /// Écrit une trame stéréo entrelacée.
    fn write(&mut self, frame: &[f32; STEREO_FRAME_SAMPLES]) {
        let [left, right] = &mut self.channels;
        for pair in frame.as_chunks::<2>().0 {
            left.push(pair[0]);
            right.push(pair[1]);
        }
        for ((resampler, input), output) in self
            .resamplers
            .iter_mut()
            .zip(&mut self.channels)
            .zip(&mut self.converted)
        {
            resampler.process(input, output);
            input.clear();
        }
        let [left, right] = &mut self.converted;
        for (left, right) in left.drain(..).zip(right.drain(..)) {
            if self.link.producer.push([left, right]).is_err() {
                break;
            }
        }
        left.clear();
        right.clear();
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
    /// Arrêt demandé après le son en cours, au plus tard à cet instant.
    finish_by: Option<Duration>,
}

impl Worker {
    /// Prépare les chaînes sur des périphériques déjà ouverts ; les formes
    /// d'onde des sons d'interface sont calculées ici, une fois.
    pub(crate) fn new(
        settings: &AudioSettings,
        bitrate: Bitrate,
        (input, output): (CaptureLink, PlaybackLink),
        clock: Box<dyn Clock>,
        links: WorkerLinks,
    ) -> Result<Self, AudioError> {
        let cues = CuePlayer::new(settings.cues, settings.cue_volume);
        Ok(Self {
            capture: CapturePipeline::new(settings, bitrate)?,
            playback: PlaybackPipeline::new(settings.user_volumes.clone(), settings.mute, cues),
            input: InputPath::new(input),
            output: OutputPath::new(output),
            clock,
            links,
            finish_by: None,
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
        if let Some(deadline) = self.finish_by {
            return self.finish_step(now, deadline);
        }
        while let Ok(frame) = self.links.incoming.try_recv() {
            if let Err(error) = self.playback.push(frame, now) {
                tracing::warn!("réception de la voix : {error}");
            }
        }
        while let Ok(frame) = self.links.share.try_recv() {
            if let Err(error) = self.playback.push_share(frame, now) {
                tracing::warn!("réception du son du partage : {error}");
            }
        }
        self.play(now);
        self.capture();
        let phase = self.capture.mic_test_phase();
        self.links
            .mic_test
            .send_if_modified(|current| std::mem::replace(current, phase) != phase);
        let noise = self.capture.noise_status();
        self.links
            .noise
            .send_if_modified(|current| std::mem::replace(current, noise) != noise);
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
            Command::NoiseReduction(level) => self.capture.set_noise_reduction(level),
            Command::EchoCancellation(toggle) => self.capture.set_echo_cancellation(toggle),
            Command::Mute(mute) => {
                self.playback.set_mute(mute);
                let speaking = self.capture.set_mute(mute);
                self.announce(speaking);
            }
            Command::Activation(activation) => self.capture.set_activation(activation),
            Command::AdminMute(admin) => {
                let speaking = self.capture.set_admin_mute(admin);
                self.announce(speaking);
            }
            Command::MicTest(action) => {
                let speaking = self.capture.mic_test(action);
                self.announce(speaking);
            }
            Command::UserVolume(user, volume) => self.playback.set_volume(user, volume),
            Command::ShareVolume(volume) => self.playback.set_share_volume(volume),
            Command::Volumes(volumes) => self.playback.set_volumes(volumes),
            Command::Bitrate(bitrate) => {
                if let Err(error) = self.capture.set_bitrate(bitrate) {
                    tracing::warn!("débit de l'encodeur : {error}");
                }
            }
            Command::Input(link) => self.input = InputPath::new(link),
            Command::Output(link) => self.output = OutputPath::new(link),
            Command::Cue(kind) => self.playback.play_cue(kind),
            Command::CuesEnabled(toggle) => self.playback.set_cues(toggle),
            Command::CueVolume(volume) => self.playback.set_cue_volume(volume),
            Command::Finish => {
                self.playback.forget_voices();
                self.finish_by = Some(self.clock.now() + FINISH_LIMIT);
            }
            Command::Stop => {}
        }
    }

    fn announce(&self, speaking: Option<SpeakingState>) {
        if let Some(state) = speaking {
            self.links.speaking.send_replace(state);
        }
    }

    /// Étape d'arrêt : le son en cours est écrit jusqu'au bout, puis le
    /// thread attend que le haut-parleur l'ait lu. Ni capture ni voix
    /// reçues : rien ne part après le départ du canal.
    fn finish_step(&mut self, now: Duration, deadline: Duration) -> Flow {
        while self.links.incoming.try_recv().is_ok() {}
        while self.links.share.try_recv().is_ok() {}
        if self.playback.cue_playing() {
            self.play(now);
        }
        let played = !self.playback.cue_playing() && self.output.link.queued() == 0;
        if played || now >= deadline {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// Garde le haut-parleur alimenté ; chaque trame jouée, relecture du
    /// test du micro et son du partage compris, sert aussi de référence à
    /// l'annulation d'écho (ramenée en mono).
    fn play(&mut self, now: Duration) {
        while self.output.needs_more() {
            let mut mix = *self.playback.voices(now);
            self.capture.replay_into(&mut mix);
            let stereo = *self.playback.render(&mix, now);
            let mut reference = [0.0; FRAME_SAMPLES];
            for (sample, pair) in reference.iter_mut().zip(stereo.as_chunks::<2>().0) {
                *sample = (pair[0] + pair[1]) * 0.5;
            }
            for half in reference.as_chunks::<BLOCK_SAMPLES>().0 {
                self.capture.render(half);
            }
            self.output.write(&stereo);
        }
    }

    fn capture(&mut self) {
        self.input.read();
        while let Some(block) = self.input.next_block() {
            let output = self.capture.process(block, self.links.key.position());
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
