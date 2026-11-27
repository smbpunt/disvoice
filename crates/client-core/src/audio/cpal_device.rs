//! Périphériques réels, par cpal. Chaque flux s'ouvre dans la configuration
//! par défaut du périphérique (fréquence, canaux, format) ; la conversion
//! vers 48 kHz mono se fait ensuite. Non testé automatiquement : les tests
//! n'ouvrent jamais de vrai périphérique.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, DeviceId, FromSample, SampleFormat, SizedSample, StreamConfig};

use super::AudioError;
use super::device::{
    CaptureLink, CaptureSink, DeviceInfo, InputDevices, OutputDevices, PlaybackLink,
    PlaybackSource, capture_ring, playback_ring,
};
use super::settings::DeviceChoice;

/// Périphériques de l'hôte audio par défaut du système.
pub(crate) struct CpalDevices;

impl InputDevices for CpalDevices {
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let devices = cpal::default_host()
            .input_devices()
            .map_err(AudioError::device)?;
        Ok(devices.filter_map(|device| info(&device)).collect())
    }

    fn open_input(&self, choice: &DeviceChoice) -> Result<CaptureLink, AudioError> {
        let host = cpal::default_host();
        let device = match choice {
            DeviceChoice::SystemDefault => host.default_input_device(),
            DeviceChoice::Device(id) => by_id(&host, id),
        }
        .ok_or_else(|| unknown(choice))?;
        let config = device.default_input_config().map_err(AudioError::device)?;
        let stream_config = config.config();
        let (sink, link) = capture_ring(stream_config.sample_rate, stream_config.channels);
        let stream = match config.sample_format() {
            SampleFormat::F32 => input_stream::<f32>(&device, &stream_config, sink),
            SampleFormat::I16 => input_stream::<i16>(&device, &stream_config, sink),
            SampleFormat::I32 => input_stream::<i32>(&device, &stream_config, sink),
            SampleFormat::U16 => input_stream::<u16>(&device, &stream_config, sink),
            format => Err(AudioError::Device(format!(
                "format non pris en charge : {format}"
            ))),
        }?;
        stream.play().map_err(AudioError::device)?;
        Ok(link(Box::new(stream)))
    }
}

impl OutputDevices for CpalDevices {
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let devices = cpal::default_host()
            .output_devices()
            .map_err(AudioError::device)?;
        Ok(devices.filter_map(|device| info(&device)).collect())
    }

    fn open_output(&self, choice: &DeviceChoice) -> Result<PlaybackLink, AudioError> {
        let host = cpal::default_host();
        let device = match choice {
            DeviceChoice::SystemDefault => host.default_output_device(),
            DeviceChoice::Device(id) => by_id(&host, id),
        }
        .ok_or_else(|| unknown(choice))?;
        let config = device.default_output_config().map_err(AudioError::device)?;
        let stream_config = config.config();
        let (source, link) = playback_ring(stream_config.sample_rate, stream_config.channels);
        let stream = match config.sample_format() {
            SampleFormat::F32 => output_stream::<f32>(&device, &stream_config, source),
            SampleFormat::I16 => output_stream::<i16>(&device, &stream_config, source),
            SampleFormat::I32 => output_stream::<i32>(&device, &stream_config, source),
            SampleFormat::U16 => output_stream::<u16>(&device, &stream_config, source),
            format => Err(AudioError::Device(format!(
                "format non pris en charge : {format}"
            ))),
        }?;
        stream.play().map_err(AudioError::device)?;
        Ok(link(Box::new(stream)))
    }
}

/// Rappel du micro : conversion et écriture dans le tampon, sans allocation.
fn input_stream<T>(
    device: &Device,
    config: &StreamConfig,
    mut sink: CaptureSink,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device
        .build_input_stream::<T, _, _>(
            *config,
            move |data: &[T], _| sink.write(data, f32::from_sample_),
            |error| tracing::warn!("flux du micro : {error}"),
            None,
        )
        .map_err(AudioError::device)
}

/// Rappel du haut-parleur : lecture du tampon et conversion, sans
/// allocation.
fn output_stream<T>(
    device: &Device,
    config: &StreamConfig,
    mut source: PlaybackSource,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream::<T, _, _>(
            *config,
            move |data: &mut [T], _| source.fill(data, T::from_sample_),
            |error| tracing::warn!("flux du haut-parleur : {error}"),
            None,
        )
        .map_err(AudioError::device)
}

fn by_id(host: &cpal::Host, id: &str) -> Option<Device> {
    let id: DeviceId = id.parse().ok()?;
    host.device_by_id(&id)
}

fn info(device: &Device) -> Option<DeviceInfo> {
    let id = device.id().ok()?.to_string();
    let name = device
        .description()
        .map(|description| description.name().to_owned())
        .unwrap_or_else(|_| device.to_string());
    Some(DeviceInfo { id, name })
}

fn unknown(choice: &DeviceChoice) -> AudioError {
    match choice {
        DeviceChoice::SystemDefault => AudioError::UnknownDevice("périphérique par défaut".into()),
        DeviceChoice::Device(id) => AudioError::UnknownDevice(id.clone()),
    }
}
