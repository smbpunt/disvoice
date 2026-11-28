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
use super::level::Level;
use super::settings::{
    AudioSettings, CueVolume, DeviceChoice, MicGain, MuteState, Toggle, UserVolume, VoiceThreshold,
};
use super::worker::{Command, Worker, WorkerLinks};
use super::{AudioError, IncomingFrame, OutgoingFrame};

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
}

/// Chaîne audio en marche : capture, traitement, lecture. Les réglages
/// s'appliquent à chaud.
pub struct AudioEngine {
    devices: Arc<Devices>,
    commands: mpsc::UnboundedSender<Command>,
    settings: AudioSettings,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    finished: Option<oneshot::Receiver<()>>,
}

impl AudioEngine {
    /// Démarre le moteur sur les périphériques du système, avec ces
    /// réglages et le débit du canal vocal (F26).
    pub async fn start(
        settings: AudioSettings,
        bitrate: Bitrate,
    ) -> Result<(Self, VoiceLink), AudioError> {
        Self::start_on(settings, bitrate, Arc::new(system_devices())).await
    }

    /// Démarre le moteur sur des périphériques donnés, à l'horloge du
    /// système.
    pub(crate) async fn start_on(
        settings: AudioSettings,
        bitrate: Bitrate,
        devices: Arc<Devices>,
    ) -> Result<(Self, VoiceLink), AudioError> {
        Self::start_with(settings, bitrate, devices, Box::new(SystemClock::new())).await
    }

    /// Démarre le moteur sur des périphériques et une horloge donnés.
    pub(crate) async fn start_with(
        settings: AudioSettings,
        bitrate: Bitrate,
        devices: Arc<Devices>,
        clock: Box<dyn Clock>,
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
        let (level_tx, level) = watch::channel(Level::SILENCE);
        let (speaking_tx, speaking) = watch::channel(SpeakingState::Silent);
        let links = WorkerLinks {
            commands: commands_rx,
            incoming: incoming_rx,
            outgoing: outgoing_tx,
            level: level_tx,
            speaking: speaking_tx,
        };
        let worker = Worker::new(&settings, bitrate, streams, clock, links)?;
        let (finished_tx, finished) = oneshot::channel::<()>();
        std::thread::Builder::new()
            .name("disvoice-audio".into())
            .spawn(move || {
                let _finished = finished_tx;
                worker.run();
            })
            .map_err(AudioError::device)?;
        let engine = Self {
            devices,
            commands,
            settings,
            level,
            speaking,
            finished: Some(finished),
        };
        Ok((engine, VoiceLink { outgoing, incoming }))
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

    /// Réduction de bruit (F23).
    pub fn set_noise_suppression(&mut self, toggle: Toggle) -> Result<(), AudioError> {
        self.command(Command::NoiseSuppression(toggle))?;
        self.settings.noise_suppression = toggle;
        Ok(())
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
