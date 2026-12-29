//! Real devices, through cpal. Each stream opens in the device's default
//! configuration (rate, channels, format); conversion to 48 kHz mono
//! happens afterwards. Not tested automatically: the tests
//! never open a real device.

use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    Device, DeviceId, FromSample, InputCallbackInfo, SampleFormat, SizedSample, StreamConfig,
};

use super::AudioError;
use super::clock::Clock;
use super::device::{
    DeviceInfo, InputDevices, OutputDevices, PlaybackLink, PlaybackSource, playback_ring,
};
use super::input_ring::{CaptureLink, CaptureSink, capture_ring};
use super::settings::DeviceChoice;

/// Devices of the system's default audio host.
pub(crate) struct CpalDevices;

impl InputDevices for CpalDevices {
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let devices = cpal::default_host()
            .input_devices()
            .map_err(AudioError::device)?;
        Ok(devices.filter_map(|device| info(&device)).collect())
    }

    fn open_input(
        &self,
        choice: &DeviceChoice,
        clock: Arc<dyn Clock>,
    ) -> Result<CaptureLink, AudioError> {
        let host = cpal::default_host();
        let device = match choice {
            DeviceChoice::SystemDefault => host.default_input_device(),
            DeviceChoice::Device(id) => by_id(&host, id),
        }
        .ok_or_else(|| unknown(choice))?;
        let config = device.default_input_config().map_err(AudioError::device)?;
        let stream_config = config.config();
        let (sink, link) = capture_ring(stream_config.sample_rate, stream_config.channels, clock);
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
        // Other than 48 kHz, the sound is converted: to know when it crackles.
        tracing::info!("speaker output opened at {} Hz", stream_config.sample_rate);
        Ok(link(Box::new(stream)))
    }
}

/// Microphone callback: conversion and write into the buffer, dated by the
/// device, without allocation.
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
            move |data: &[T], info: &InputCallbackInfo| {
                // How long ago the first sample was captured, according to
                // the system; nothing if its two instants contradict.
                let stamp = info.timestamp();
                let age = stamp.callback.checked_duration_since(stamp.capture);
                sink.write_aged(data, age, f32::from_sample_);
            },
            |error| tracing::warn!("microphone stream: {error}"),
            None,
        )
        .map_err(AudioError::device)
}

/// Speaker callback: reading the buffer and conversion, without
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
            |error| tracing::warn!("speaker stream: {error}"),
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
