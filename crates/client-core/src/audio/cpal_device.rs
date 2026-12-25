//! Real devices, through cpal. Each stream opens in the device's default
//! configuration (rate, channels, format), except for the length of its calls
//! on macOS ([`super::call_length`]); conversion to 48 kHz mono happens
//! afterwards. Not tested automatically: the tests
//! never open a real device.

use std::ops::RangeInclusive;
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, DeviceId, FromSample, InputCallbackInfo, SampleFormat, SizedSample,
    StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};

use super::AudioError;
use super::call_length::{CallLength, Way, first_accepted, settings};
use super::clock::Clock;
use super::device::{
    DeviceInfo, InputDevices, OutputDevices, PlaybackLink, PlaybackSource, playback_ring,
};
use super::input_ring::{CaptureLink, CaptureSink, capture_ring};
use super::settings::DeviceChoice;

/// Is the length of the calls ours to choose? On macOS only: the others keep
/// their setting ([`super::call_length`]).
const CHOOSES_CALLS: bool = cfg!(target_os = "macos");

/// Devices of the system's default audio host.
pub(crate) struct CpalDevices;

impl InputDevices for CpalDevices {
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let devices = cpal::default_host()
            .input_devices()
            .map_err(AudioError::device)?;
        Ok(devices.filter_map(|device| info(&device)).collect())
    }

    fn takes_short_calls(&self, choice: &DeviceChoice) -> bool {
        CHOOSES_CALLS
            && input_device(choice).is_ok_and(|(_, config)| {
                !sizes(CallLength::Short, Way::Microphone, &config).is_empty()
            })
    }

    fn open_input(
        &self,
        choice: &DeviceChoice,
        clock: Arc<dyn Clock>,
        calls: CallLength,
    ) -> Result<CaptureLink, AudioError> {
        let (device, config) = input_device(choice)?;
        first_accepted(sizes(calls, Way::Microphone, &config), |size| {
            start_input(&device, &config, size, Arc::clone(&clock))
        })
    }
}

impl OutputDevices for CpalDevices {
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let devices = cpal::default_host()
            .output_devices()
            .map_err(AudioError::device)?;
        Ok(devices.filter_map(|device| info(&device)).collect())
    }

    fn takes_short_calls(&self, choice: &DeviceChoice) -> bool {
        CHOOSES_CALLS
            && output_device(choice).is_ok_and(|(_, config)| {
                !sizes(CallLength::Short, Way::Speaker, &config).is_empty()
            })
    }

    fn open_output(
        &self,
        choice: &DeviceChoice,
        calls: CallLength,
    ) -> Result<PlaybackLink, AudioError> {
        let (device, config) = output_device(choice)?;
        first_accepted(sizes(calls, Way::Speaker, &config), |size| {
            start_output(&device, &config, size)
        })
    }
}

/// Chosen microphone and its default configuration.
fn input_device(choice: &DeviceChoice) -> Result<(Device, SupportedStreamConfig), AudioError> {
    let host = cpal::default_host();
    let device = match choice {
        DeviceChoice::SystemDefault => host.default_input_device(),
        DeviceChoice::Device(id) => by_id(&host, id),
    }
    .ok_or_else(|| unknown(choice))?;
    let config = device.default_input_config().map_err(AudioError::device)?;
    Ok((device, config))
}

/// Chosen speaker and its default configuration.
fn output_device(choice: &DeviceChoice) -> Result<(Device, SupportedStreamConfig), AudioError> {
    let host = cpal::default_host();
    let device = match choice {
        DeviceChoice::SystemDefault => host.default_output_device(),
        DeviceChoice::Device(id) => by_id(&host, id),
    }
    .ok_or_else(|| unknown(choice))?;
    let config = device.default_output_config().map_err(AudioError::device)?;
    Ok((device, config))
}

/// Settings to try for the length of the calls.
fn sizes(calls: CallLength, way: Way, config: &SupportedStreamConfig) -> Vec<BufferSize> {
    let range: Option<RangeInclusive<u32>> = match config.buffer_size() {
        SupportedBufferSize::Range { min, max } if CHOOSES_CALLS => Some(*min..=*max),
        SupportedBufferSize::Range { .. } | SupportedBufferSize::Unknown => None,
    };
    settings(calls, way, config.sample_rate(), range)
}

/// Opens and starts a microphone.
fn start_input(
    device: &Device,
    config: &SupportedStreamConfig,
    buffer_size: BufferSize,
    clock: Arc<dyn Clock>,
) -> Result<CaptureLink, AudioError> {
    let stream_config = StreamConfig {
        buffer_size,
        ..config.config()
    };
    let (sink, link) = capture_ring(stream_config.sample_rate, stream_config.channels, clock);
    let stream = match config.sample_format() {
        SampleFormat::F32 => input_stream::<f32>(device, &stream_config, sink),
        SampleFormat::I16 => input_stream::<i16>(device, &stream_config, sink),
        SampleFormat::I32 => input_stream::<i32>(device, &stream_config, sink),
        SampleFormat::U16 => input_stream::<u16>(device, &stream_config, sink),
        format => Err(unsupported(format)),
    }?;
    stream.play().map_err(AudioError::device)?;
    Ok(link(Box::new(stream)))
}

/// Opens and starts a speaker.
fn start_output(
    device: &Device,
    config: &SupportedStreamConfig,
    buffer_size: BufferSize,
) -> Result<PlaybackLink, AudioError> {
    let stream_config = StreamConfig {
        buffer_size,
        ..config.config()
    };
    let (source, link) = playback_ring(stream_config.sample_rate, stream_config.channels);
    let stream = match config.sample_format() {
        SampleFormat::F32 => output_stream::<f32>(device, &stream_config, source),
        SampleFormat::I16 => output_stream::<i16>(device, &stream_config, source),
        SampleFormat::I32 => output_stream::<i32>(device, &stream_config, source),
        SampleFormat::U16 => output_stream::<u16>(device, &stream_config, source),
        format => Err(unsupported(format)),
    }?;
    stream.play().map_err(AudioError::device)?;
    Ok(link(Box::new(stream)))
}

fn unsupported(format: SampleFormat) -> AudioError {
    AudioError::Device(format!("unsupported sample format: {format}"))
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
