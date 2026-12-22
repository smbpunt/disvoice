//! Slow calls to the devices, made outside the Tokio tasks.

use std::sync::Arc;

use crate::audio::AudioError;
use crate::audio::cpal_device::CpalDevices;
use crate::audio::device::{DeviceInfo, Devices};

/// System devices, through cpal.
pub(crate) fn system_devices() -> Devices {
    Devices {
        inputs: Box::new(CpalDevices),
        outputs: Box::new(CpalDevices),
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
