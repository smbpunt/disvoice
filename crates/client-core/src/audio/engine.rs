//! Moteur audio : démarre le thread de traitement et les périphériques, et
//! l'expose par messages. Il ne connaît pas le transport : il rend des
//! trames Opus à envoyer et accepte celles reçues, à relier par l'appelant
//! à une [`crate::VoiceSession`].
//!
//! Énumérer et ouvrir un périphérique peut prendre du temps : ces appels
//! passent par `spawn_blocking`, ni sur une tâche Tokio ni sur le thread de
//! traitement, qui reçoit ensuite les flux déjà ouverts.

use std::collections::BTreeMap;
use std::sync::Arc;

use disvoice_protocol::{Bitrate, SpeakingState, UserId};
use tokio::sync::{mpsc, oneshot, watch};

use super::clock::{Clock, SystemClock};
use super::cpal_device::CpalDevices;
use super::cue::CueKind;
use super::device::{CaptureLink, DeviceInfo, Devices, PlaybackLink};
use super::gate::AdminMute;
use super::level::Level;
use super::mic_test::{MicTestAction, MicTestPhase};
use super::settings::{
    Activation, AudioSettings, CueVolume, DeviceChoice, MicGain, MuteState, NoiseReduction, Toggle,
    UserVolume, VoiceThreshold,
};
use super::worker::{Command, Worker, WorkerLinks};
use super::{AudioError, IncomingFrame, NoiseStatus, OutgoingFrame};
use crate::input::KeyState;

/// Trames à envoyer en attente (un peu plus d'une seconde).
const OUTGOING_CAPACITY: usize = 64;

/// Trames reçues en attente de traitement.
const INCOMING_CAPACITY: usize = 256;

/// Extrémités « transport » du moteur. Typiquement, une tâche envoie chaque
/// trame de `outgoing` par [`crate::VoiceSession::send_frame`] et pousse
/// dans `incoming` (par `try_send`) chaque trame de
/// [`crate::VoiceSession::next_frame`].
#[derive(Debug)]
pub struct VoiceLink {
    /// Trames Opus de la voix locale, seulement quand on parle.
    pub outgoing: mpsc::Receiver<OutgoingFrame>,
    /// Trames Opus des autres participants.
    pub incoming: mpsc::Sender<IncomingFrame>,
    /// Trames Opus stéréo du son du partage regardé (F122, F123), le
    /// partageur dans `user_id` : jouées à leur propre volume, sans
    /// annulation d'écho ni réduction de bruit.
    pub share: mpsc::Sender<IncomingFrame>,
}

/// Chaîne audio en marche : capture, traitement, lecture. Les réglages
/// s'appliquent à chaud.
pub struct AudioEngine {
    devices: Arc<Devices>,
    commands: mpsc::UnboundedSender<Command>,
    settings: AudioSettings,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    noise: watch::Receiver<NoiseStatus>,
    finished: Option<oneshot::Receiver<()>>,
}

impl AudioEngine {
    /// Démarre le moteur sur les périphériques du système, avec ces
    /// réglages, le débit du canal vocal (F26) et l'état de la touche de
    /// push-to-talk (F102), écrit par une [`super::InputListener`].
    pub async fn start(
        settings: AudioSettings,
        bitrate: Bitrate,
        key: KeyState,
    ) -> Result<(Self, VoiceLink), AudioError> {
        Self::start_on(settings, bitrate, Arc::new(system_devices()), key).await
    }

    /// Démarre le moteur sur des périphériques donnés, à l'horloge du
    /// système.
    pub(crate) async fn start_on(
        settings: AudioSettings,
        bitrate: Bitrate,
        devices: Arc<Devices>,
        key: KeyState,
    ) -> Result<(Self, VoiceLink), AudioError> {
        let clock = Box::new(SystemClock::new());
        Self::start_with(settings, bitrate, devices, clock, key).await
    }

    /// Démarre le moteur sur des périphériques et une horloge donnés.
    pub(crate) async fn start_with(
        settings: AudioSettings,
        bitrate: Bitrate,
        devices: Arc<Devices>,
        clock: Box<dyn Clock>,
        key: KeyState,
    ) -> Result<(Self, VoiceLink), AudioError> {
        let (input, output) = (settings.input.clone(), settings.output.clone());
        let streams = blocking(&devices, move |devices| {
            let input = devices.inputs.open_input(&input)?;
            Ok((input, devices.outputs.open_output(&output)?))
        })
        .await?;
        let (commands, commands_rx) = mpsc::unbounded_channel();
        let (outgoing_tx, outgoing) = mpsc::channel(OUTGOING_CAPACITY);
        let (incoming, incoming_rx) = mpsc::channel(INCOMING_CAPACITY);
        let (share, share_rx) = mpsc::channel(INCOMING_CAPACITY);
        let (level_tx, level) = watch::channel(Level::SILENCE);
        let (speaking_tx, speaking) = watch::channel(SpeakingState::Silent);
        let (mic_test_tx, mic_test) = watch::channel(MicTestPhase::Idle);
        let (noise_tx, noise) = watch::channel(NoiseStatus::AsChosen);
        let links = WorkerLinks {
            commands: commands_rx,
            incoming: incoming_rx,
            share: share_rx,
            outgoing: outgoing_tx,
            level: level_tx,
            speaking: speaking_tx,
            mic_test: mic_test_tx,
            noise: noise_tx,
            key,
        };
        let worker = Worker::new(&settings, bitrate, streams, clock, links)?;
        let finished = spawn_worker(worker)?;
        let engine = Self {
            devices,
            commands,
            settings,
            level,
            speaking,
            mic_test,
            noise,
            finished: Some(finished),
        };
        let link = VoiceLink {
            outgoing,
            incoming,
            share,
        };
        Ok((engine, link))
    }

    /// Réglages en vigueur, à persister.
    pub fn settings(&self) -> &AudioSettings {
        &self.settings
    }

    /// Niveau du micro après traitement, mis à jour toutes les 10 ms (F20).
    pub fn level(&self) -> watch::Receiver<Level> {
        self.level.clone()
    }

    /// Parle-t-on ? Chaque changement est à envoyer au serveur par
    /// [`crate::Connection::set_speaking`] (F25).
    pub fn speaking(&self) -> watch::Receiver<SpeakingState> {
        self.speaking.clone()
    }

    /// Gain du micro (F23).
    pub fn set_gain(&mut self, gain: MicGain) -> Result<(), AudioError> {
        self.command(Command::Gain(gain))?;
        self.settings.gain = gain;
        Ok(())
    }

    /// Seuil d'activation vocale (F20).
    pub fn set_threshold(&mut self, threshold: VoiceThreshold) -> Result<(), AudioError> {
        self.command(Command::Threshold(threshold))?;
        self.settings.threshold = threshold;
        Ok(())
    }

    /// Étape du test du micro (F127).
    pub(crate) fn mic_test(&self) -> watch::Receiver<MicTestPhase> {
        self.mic_test.clone()
    }

    /// État de la réduction de bruit : « Avancée » indisponible (F126).
    pub(crate) fn noise_status(&self) -> watch::Receiver<NoiseStatus> {
        self.noise.clone()
    }

    /// Commence ou arrête le test du micro (F127) ; rien n'est envoyé
    /// pendant le test.
    pub(crate) fn drive_mic_test(&self, action: MicTestAction) -> Result<(), AudioError> {
        self.command(Command::MicTest(action))
    }

    /// Réduction de bruit (F126).
    pub fn set_noise_reduction(&mut self, level: NoiseReduction) -> Result<(), AudioError> {
        self.command(Command::NoiseReduction(level))?;
        self.settings.noise_reduction = level;
        Ok(())
    }

    /// Activation vocale ou push-to-talk (F99).
    pub fn set_activation(&mut self, activation: Activation) -> Result<(), AudioError> {
        self.command(Command::Activation(activation))?;
        self.settings.activation = activation;
        Ok(())
    }

    /// Coupure du micro par un admin (F102, F108) : elle passe avant la
    /// touche de push-to-talk et l'activation vocale.
    pub(crate) fn set_admin_mute(&self, admin: AdminMute) -> Result<(), AudioError> {
        self.command(Command::AdminMute(admin))
    }

    /// Annulation d'écho (F23).
    pub fn set_echo_cancellation(&mut self, toggle: Toggle) -> Result<(), AudioError> {
        self.command(Command::EchoCancellation(toggle))?;
        self.settings.echo_cancellation = toggle;
        Ok(())
    }

    /// Micro et casque (F21).
    pub fn set_mute(&mut self, mute: MuteState) -> Result<(), AudioError> {
        self.command(Command::Mute(mute))?;
        self.settings.mute = mute;
        Ok(())
    }

    /// Volume local d'un autre utilisateur (F24).
    pub fn set_user_volume(&mut self, user: UserId, volume: UserVolume) -> Result<(), AudioError> {
        self.command(Command::UserVolume(user, volume))?;
        self.settings.user_volumes.insert(user, volume);
        Ok(())
    }

    /// Volume du partage regardé (F123), à part de celui des voix ;
    /// « Casque coupé » le coupe aussi.
    pub fn set_share_volume(&mut self, volume: UserVolume) -> Result<(), AudioError> {
        self.command(Command::ShareVolume(volume))?;
        self.settings.share_volume = volume;
        Ok(())
    }

    /// Remplace tous les volumes par utilisateur (F24), par exemple en
    /// passant au vocal d'un autre serveur, où les identifiants diffèrent.
    pub fn set_user_volumes(
        &mut self,
        volumes: BTreeMap<UserId, UserVolume>,
    ) -> Result<(), AudioError> {
        self.command(Command::Volumes(volumes.clone()))?;
        self.settings.user_volumes = volumes;
        Ok(())
    }

    /// Débit d'encodage, celui du canal vocal (F26).
    pub fn set_bitrate(&self, bitrate: Bitrate) -> Result<(), AudioError> {
        self.command(Command::Bitrate(bitrate))
    }

    /// Joue un son d'interface, localement (F58, F59) ; rien si les sons
    /// sont coupés ou le casque coupé (F60).
    pub fn play_cue(&self, kind: CueKind) -> Result<(), AudioError> {
        self.command(Command::Cue(kind))
    }

    /// Case « Sons d'interface » (F60).
    pub fn set_cues(&mut self, toggle: Toggle) -> Result<(), AudioError> {
        self.command(Command::CuesEnabled(toggle))?;
        self.settings.cues = toggle;
        Ok(())
    }

    /// Volume des sons d'interface (F60).
    pub fn set_cue_volume(&mut self, volume: CueVolume) -> Result<(), AudioError> {
        self.command(Command::CueVolume(volume))?;
        self.settings.cue_volume = volume;
        Ok(())
    }

    /// Périphériques d'entrée disponibles (F22).
    pub async fn input_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.inputs.inputs()).await
    }

    /// Périphériques de sortie disponibles (F22).
    pub async fn output_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.outputs.outputs()).await
    }

    /// Change de micro à chaud (F22) ; en cas d'échec, l'ancien reste actif.
    pub async fn set_input_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let device = choice.clone();
        let link: CaptureLink = blocking(&self.devices, move |devices| {
            devices.inputs.open_input(&device)
        })
        .await?;
        self.command(Command::Input(link))?;
        self.settings.input = choice;
        Ok(())
    }

    /// Change de haut-parleur à chaud (F22) ; en cas d'échec, l'ancien reste
    /// actif.
    pub async fn set_output_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let device = choice.clone();
        let link: PlaybackLink = blocking(&self.devices, move |devices| {
            devices.outputs.open_output(&device)
        })
        .await?;
        self.command(Command::Output(link))?;
        self.settings.output = choice;
        Ok(())
    }

    /// Arrête le moteur et attend la fermeture des périphériques.
    pub async fn stop(self) {
        self.stop_with(Command::Stop).await;
    }

    /// Arrête le moteur une fois le son d'interface en cours joué en entier
    /// (son de départ, F58) ; dès l'appel, plus rien n'est capté ni envoyé.
    /// Attend la fermeture des périphériques.
    pub async fn finish(self) {
        self.stop_with(Command::Finish).await;
    }

    async fn stop_with(mut self, command: Command) {
        let _ = self.commands.send(command);
        if let Some(finished) = self.finished.take() {
            let _ = finished.await;
        }
    }

    fn command(&self, command: Command) -> Result<(), AudioError> {
        self.commands.send(command).map_err(|_| AudioError::Stopped)
    }
}

/// Périphériques du système, par cpal.
pub(crate) fn system_devices() -> Devices {
    Devices {
        inputs: Box::new(CpalDevices),
        outputs: Box::new(CpalDevices),
    }
}

/// Périphériques d'entrée et de sortie disponibles (F22), sans moteur en
/// marche.
pub(crate) async fn list_devices(
    devices: &Arc<Devices>,
) -> Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), AudioError> {
    blocking(devices, |devices| {
        Ok((devices.inputs.inputs()?, devices.outputs.outputs()?))
    })
    .await
}

/// Lance le fil du moteur ; le récepteur rendu se ferme quand il s'arrête.
fn spawn_worker(worker: Worker) -> Result<oneshot::Receiver<()>, AudioError> {
    let (finished_tx, finished) = oneshot::channel::<()>();
    std::thread::Builder::new()
        .name("disvoice-audio".into())
        .spawn(move || {
            let _finished = finished_tx;
            worker.run();
        })
        .map_err(AudioError::device)?;
    Ok(finished)
}

/// Appel lent aux périphériques, hors des tâches Tokio.
async fn blocking<T, F>(devices: &Arc<Devices>, call: F) -> Result<T, AudioError>
where
    T: Send + 'static,
    F: FnOnce(&Devices) -> Result<T, AudioError> + Send + 'static,
{
    let devices = Arc::clone(devices);
    tokio::task::spawn_blocking(move || call(&devices))
        .await
        .map_err(|_| AudioError::Stopped)?
}

impl std::fmt::Debug for AudioEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AudioEngine")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        // Sans attendre : le thread s'arrête de lui-même à la prochaine étape.
        let _ = self.commands.send(Command::Stop);
    }
}

#[cfg(test)]
mod tests;
