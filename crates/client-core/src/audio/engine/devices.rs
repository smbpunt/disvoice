//! Devices of the engine: their lists and their change while it runs. These
//! calls are slow: they are made outside the Tokio tasks.

use std::sync::Arc;

use super::AudioEngine;
use crate::audio::AudioError;
use crate::audio::call_length::Way;
use crate::audio::cpal_device::CpalDevices;
use crate::audio::device::{DeviceInfo, Devices};
use crate::audio::settings::DeviceChoice;
use crate::audio::streams::{self, Replaced, Route};
use crate::audio::worker::Command;

/// System devices, through cpal.
pub(crate) fn system_devices() -> Devices {
    Devices {
        inputs: Box::new(CpalDevices),
        outputs: Box::new(CpalDevices),
    }
}

impl AudioEngine {
    /// Available input devices (F22).
    pub async fn input_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.inputs.inputs()).await
    }

    /// Available output devices (F22).
    pub async fn output_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.outputs.outputs()).await
    }

    /// Changes microphone live (F22); on failure, the old one stays active.
    pub async fn set_input_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let route = Route {
            input: choice.clone(),
            output: self.settings.output.clone(),
        };
        self.change_device(route, Way::Microphone).await?;
        self.settings.input = choice;
        Ok(())
    }

    /// Changes speaker live (F22); on failure, the old one stays
    /// active.
    pub async fn set_output_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let route = Route {
            input: self.settings.input.clone(),
            output: choice.clone(),
        };
        self.change_device(route, Way::Speaker).await?;
        self.settings.output = choice;
        Ok(())
    }

    /// Goes over to `route`, whose `changed` device is new. The other one is
    /// reopened too when the length of its calls has to follow.
    async fn change_device(&mut self, route: Route, changed: Way) -> Result<(), AudioError> {
        let (current, clock) = (self.calls, Arc::clone(&self.clock));
        let (replaced, calls) = blocking(&self.devices, move |devices| {
            streams::replace(devices, &route, changed, current, &clock)
        })
        .await?;
        match replaced {
            Replaced::Input(link) => self.command(Command::Input(link))?,
            Replaced::Output(link) => self.command(Command::Output(link))?,
            Replaced::Both((input, output)) => {
                self.command(Command::Input(input))?;
                self.command(Command::Output(output))?;
            }
        }
        self.calls = calls;
        Ok(())
    }
}

/// Available input and output devices (F22), without a running
/// engine.
pub(crate) async fn list_devices(
    devices: &Arc<Devices>,
) -> Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), AudioError> {
    blocking(devices, |devices| {
        Ok((devices.inputs.inputs()?, devices.outputs.outputs()?))
    })
    .await
}

/// Slow call to the devices, outside Tokio tasks.
pub(super) async fn blocking<T, F>(devices: &Arc<Devices>, call: F) -> Result<T, AudioError>
where
    T: Send + 'static,
    F: FnOnce(&Devices) -> Result<T, AudioError> + Send + 'static,
{
    let devices = Arc::clone(devices);
    tokio::task::spawn_blocking(move || call(&devices))
        .await
        .map_err(|_| AudioError::Stopped)?
}
