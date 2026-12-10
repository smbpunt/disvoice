//! Tools shared by the Media Foundation MFTs (encoder and decoder):
//! media types, in-memory samples, reading of outputs. Called
//! only from the COM thread that owns the MFT ([`super::com::Worker`]).

use std::mem::ManuallyDrop;

use disvoice_client_core::media::{FrameSize, MediaError};
use windows::Win32::Media::MediaFoundation::{
    ICodecAPI, IMFMediaType, IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MFMediaType_Video,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::GUID;

use super::com::failed;
use super::mfplat::Mfplat;
use super::ticks::pack;

/// Outputs read in a row at most by a `drain` (an MFT that would announce
/// type changes endlessly does not block the thread).
pub(super) const MAX_OUTPUTS_PER_DRAIN: usize = 64;

/// Video type: `subtype` (NV12, H.264), size and frame rate, progressive.
pub(super) fn video_type(
    api: Mfplat,
    subtype: &GUID,
    size: FrameSize,
    frame_rate: u32,
) -> Result<IMFMediaType, MediaError> {
    let media_type = api.create_media_type()?;
    // SAFETY: new media type, owned here; attributes and values of the
    // type each key expects.
    unsafe {
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .and_then(|()| media_type.SetGUID(&MF_MT_SUBTYPE, subtype))
            .and_then(|()| {
                media_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(size.width(), size.height()))
            })
            .and_then(|()| media_type.SetUINT64(&MF_MT_FRAME_RATE, pack(frame_rate.max(1), 1)))
            .and_then(|()| media_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1)))
            .and_then(|()| {
                media_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            })
            .map_err(failed("attributs du type vidéo"))?;
        Ok(media_type)
    }
}

/// In-memory sample that contains a copy of `data`.
pub(super) fn memory_sample(
    api: Mfplat,
    data: &[u8],
    time: i64,
    duration: i64,
) -> Result<IMFSample, MediaError> {
    let length = u32::try_from(data.len())
        .map_err(|_| MediaError::InvalidFrame("échantillon trop grand"))?;
    let buffer = api.create_memory_buffer(length)?;
    let sample = api.create_sample()?;
    // SAFETY: new buffer of at least `length` bytes, locked during the
    // copy of `length` bytes then unlocked; the sample retains the
    // buffer.
    unsafe {
        let mut target = std::ptr::null_mut();
        buffer
            .Lock(&mut target, None, None)
            .map_err(failed("IMFMediaBuffer::Lock"))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
        buffer.Unlock().map_err(failed("IMFMediaBuffer::Unlock"))?;
        buffer
            .SetCurrentLength(length)
            .map_err(failed("SetCurrentLength"))?;
        sample
            .AddBuffer(&buffer)
            .and_then(|()| sample.SetSampleTime(time))
            .and_then(|()| sample.SetSampleDuration(duration))
            .map_err(failed("échantillon"))?;
        Ok(sample)
    }
}

/// Result of a `ProcessOutput`.
pub(super) enum Output {
    /// A ready output.
    Sample(IMFSample),
    /// The MFT is waiting for more input.
    NeedMoreInput,
    /// The output type changed: to renegotiate before reading again.
    StreamChange,
}

/// A call to `ProcessOutput` on stream 0, with our sample if the
/// MFT does not provide its own.
pub(super) fn process_output(api: Mfplat, transform: &IMFTransform) -> Result<Output, MediaError> {
    // SAFETY: reading the needs of stream 0 of a live MFT, in its thread.
    let info =
        unsafe { transform.GetOutputStreamInfo(0) }.map_err(failed("GetOutputStreamInfo"))?;
    let provided =
        (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
    let ours = if info.dwFlags & provided != 0 {
        None
    } else {
        let buffer = api.create_memory_buffer(info.cbSize.max(1))?;
        let sample = api.create_sample()?;
        // SAFETY: new sample and buffer, owned here.
        unsafe { sample.AddBuffer(&buffer) }.map_err(failed("AddBuffer"))?;
        Some(sample)
    };
    // SAFETY: the output structure is owned here; its two
    // `ManuallyDrop` fields are taken back (hence freed once) right after
    // the call, whether the MFT filled our sample or provided its own.
    unsafe {
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(ours),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        let result = transform.ProcessOutput(0, &mut buffers, &mut status);
        let sample = ManuallyDrop::take(&mut buffers[0].pSample);
        drop(ManuallyDrop::take(&mut buffers[0].pEvents));
        match result {
            Ok(()) => sample
                .map(Output::Sample)
                .ok_or_else(|| MediaError::Codec("ProcessOutput sans échantillon".into())),
            Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                Ok(Output::NeedMoreInput)
            }
            Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::StreamChange),
            Err(error) => Err(failed("ProcessOutput")(error)),
        }
    }
}

/// Bytes of a sample (buffers laid end to end) and its instant.
pub(super) fn sample_bytes(sample: &IMFSample) -> Result<(Vec<u8>, i64), MediaError> {
    // SAFETY: contiguous buffer locked during the copy of `length`
    // bytes, the current length returned by the lock itself.
    unsafe {
        let buffer = sample
            .ConvertToContiguousBuffer()
            .map_err(failed("ConvertToContiguousBuffer"))?;
        let mut source = std::ptr::null_mut();
        let mut length = 0u32;
        buffer
            .Lock(&mut source, None, Some(&mut length))
            .map_err(failed("IMFMediaBuffer::Lock"))?;
        let data = if source.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(source, length as usize).to_vec()
        };
        buffer.Unlock().map_err(failed("IMFMediaBuffer::Unlock"))?;
        let time = sample.GetSampleTime().unwrap_or(0);
        Ok((data, time))
    }
}

/// Value of a "blob" attribute (sequence header), if present.
pub(super) fn blob(media_type: &IMFMediaType, key: &GUID) -> Option<Vec<u8>> {
    // SAFETY: buffer of the size announced by `GetBlobSize`, filled by
    // `GetBlob` which does not exceed the given slice.
    unsafe {
        let size = media_type.GetBlobSize(key).ok()?;
        let mut data = vec![0u8; size as usize];
        media_type.GetBlob(key, &mut data, None).ok()?;
        Some(data)
    }
}

/// Sets a codec property; returns `false` if it refuses (encoders
/// do not all accept the same ones).
pub(super) fn set_codec_value(codec: &ICodecAPI, key: &GUID, value: VARIANT) -> bool {
    // SAFETY: key and VARIANT valid during the call; the VARIANT stays
    // owned here (the codec copies its value).
    unsafe { codec.SetValue(key, &value) }.is_ok()
}
