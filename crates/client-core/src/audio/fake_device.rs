//! Périphériques de test : aucun matériel. Chaque ouverture remet au test
//! l'extrémité temps réel du flux (où il écrit le « micro » et lit le
//! « haut-parleur »), comme le ferait le rappel d'un vrai périphérique.

use std::sync::mpsc;

use super::AudioError;
use super::device::{
    CaptureLink, CaptureSink, DeviceInfo, InputDevices, OutputDevices, PlaybackLink,
    PlaybackSource, capture_ring, playback_ring,
};
use super::settings::DeviceChoice;

/// Flux ouvert par le moteur, remis au test.
pub(crate) enum FakeStream {
    /// Micro : le test y écrit.
    Input { device: String, sink: CaptureSink },
    /// Haut-parleur : le test y lit.
    Output {
        device: String,
        source: PlaybackSource,
    },
}

/// Périphériques simulés, tous au même format.
#[derive(Clone)]
pub(crate) struct FakeDevices {
    names: Vec<String>,
    sample_rate: u32,
    channels: u16,
    opened: mpsc::Sender<FakeStream>,
}

impl FakeDevices {
    /// Périphériques `names` (le premier est celui par défaut) ; les flux
    /// ouverts arrivent sur le récepteur rendu.
    pub(crate) fn new(
        names: &[&str],
        sample_rate: u32,
        channels: u16,
    ) -> (Self, mpsc::Receiver<FakeStream>) {
        let (opened, streams) = mpsc::channel();
        let devices = Self {
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            sample_rate,
            channels,
            opened,
        };
        (devices, streams)
    }

    fn list(&self) -> Vec<DeviceInfo> {
        self.names
            .iter()
            .map(|name| DeviceInfo {
                id: format!("fake:{name}"),
                name: name.clone(),
            })
            .collect()
    }

    fn resolve(&self, choice: &DeviceChoice) -> Result<String, AudioError> {
        let found = match choice {
            DeviceChoice::SystemDefault => self.names.first().cloned(),
            DeviceChoice::Device(id) => id
                .strip_prefix("fake:")
                .filter(|name| self.names.iter().any(|known| known == name))
                .map(str::to_owned),
        };
        found.ok_or_else(|| AudioError::UnknownDevice(format!("{choice:?}")))
    }

    fn deliver(&self, stream: FakeStream) -> Result<(), AudioError> {
        self.opened
            .send(stream)
            .map_err(|_| AudioError::Device("test terminé".into()))
    }
}

impl InputDevices for FakeDevices {
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        Ok(self.list())
    }

    fn open_input(&self, choice: &DeviceChoice) -> Result<CaptureLink, AudioError> {
        let device = self.resolve(choice)?;
        let (sink, link) = capture_ring(self.sample_rate, self.channels);
        self.deliver(FakeStream::Input { device, sink })?;
        Ok(link(Box::new(())))
    }
}

impl OutputDevices for FakeDevices {
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        Ok(self.list())
    }

    fn open_output(&self, choice: &DeviceChoice) -> Result<PlaybackLink, AudioError> {
        let device = self.resolve(choice)?;
        let (source, link) = playback_ring(self.sample_rate, self.channels);
        self.deliver(FakeStream::Output { device, source })?;
        Ok(link(Box::new(())))
    }
}
