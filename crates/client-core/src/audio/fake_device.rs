//! Test devices: no hardware. Each opening hands the test
//! the real-time end of the stream (where it writes the "microphone" and reads the
//! "speaker"), as the callback of a real device would.

use std::sync::{Arc, Mutex, PoisonError, mpsc};

use super::AudioError;
use super::clock::Clock;
use super::device::{
    DeviceInfo, InputDevices, OutputDevices, PlaybackLink, PlaybackSource, playback_ring,
};
use super::input_ring::{CaptureLink, CaptureSink, capture_ring};
use super::settings::DeviceChoice;

/// Stream opened by the engine, handed to the test.
pub(crate) enum FakeStream {
    /// Microphone: the test writes into it.
    Input { device: String, sink: CaptureSink },
    /// Speaker: the test reads from it.
    Output {
        device: String,
        source: PlaybackSource,
    },
}

/// Simulated devices, all in the same format.
#[derive(Clone)]
pub(crate) struct FakeDevices {
    names: Vec<String>,
    sample_rate: u32,
    channels: u16,
    opened: mpsc::Sender<FakeStream>,
    /// Held by the test: the openings of a microphone wait for it.
    inputs_held: Arc<Mutex<()>>,
}

impl FakeDevices {
    /// Devices `names` (the first is the default one); the opened
    /// streams arrive on the returned receiver.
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
            inputs_held: Arc::default(),
        };
        (devices, streams)
    }

    /// Blocks the openings of a microphone as long as the test holds the
    /// lock, like a slow driver.
    pub(crate) fn inputs_held(&self) -> Arc<Mutex<()>> {
        Arc::clone(&self.inputs_held)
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
            .map_err(|_| AudioError::Device("test finished".into()))
    }
}

impl InputDevices for FakeDevices {
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        Ok(self.list())
    }

    fn open_input(
        &self,
        choice: &DeviceChoice,
        clock: Arc<dyn Clock>,
    ) -> Result<CaptureLink, AudioError> {
        drop(
            self.inputs_held
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let device = self.resolve(choice)?;
        let (sink, link) = capture_ring(self.sample_rate, self.channels, clock);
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
