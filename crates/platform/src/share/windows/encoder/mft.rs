//! Choice and setup of the H.264 encoder MFT: enumeration (hardware then
//! software), activation, bitrate and latency settings, input types
//! (in-memory NV12) and output types (H.264 Baseline).

use disvoice_client_core::media::{EncoderTarget, FrameSize, MediaError};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonMeanBitRate,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFActivate, IMFTransform,
    MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_MPEG2_PROFILE, MF_MT_VIDEO_NOMINAL_RANGE,
    MF_MT_YUV_MATRIX, MF_TRANSFORM_ASYNC, MF_TRANSFORM_ASYNC_UNLOCK, MFMediaType_Video,
    MFNominalRange_16_235, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_FRIENDLY_NAME_Attribute,
    MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_REGISTER_TYPE_INFO,
    MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoTransferMatrix_BT709,
    eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_Base,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Interface as _, PWSTR};

#[cfg(test)]
use super::super::com::ComApartment;
use super::super::com::failed;
use super::super::mf::{set_codec_value, video_type};
#[cfg(test)]
use super::super::mfplat::MediaFoundation;
use super::super::mfplat::Mfplat;
use super::super::rates::Rates;
use super::EncoderChoice;

/// Frames between two keyframes imposed by the encoder: one minute.
/// The pipeline requests the others (arriving viewer, loss).
const GOP_SECONDS: u32 = 60;

/// Activated and set-up encoder MFT.
pub(super) struct Mft {
    pub(super) transform: IMFTransform,
    pub(super) codec: Option<ICodecAPI>,
    /// Activation object, closed (`ShutdownObject`) after the MFT.
    pub(super) activate: IMFActivate,
    pub(super) name: String,
    pub(super) hardware: bool,
    /// Asynchronous MFT (hardware encoders): driven by its events.
    pub(super) asynchronous: bool,
}

/// An encoder found, not yet activated.
struct Candidate {
    activate: IMFActivate,
    name: String,
    hardware: bool,
}

/// System H.264 encoders, NV12 → H.264, for `flags`.
fn enumerate(api: Mfplat, flags: MFT_ENUM_FLAG, hardware: bool) -> Vec<Candidate> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let listed = api.enum_ex(
        MFT_CATEGORY_VIDEO_ENCODER,
        flags | MFT_ENUM_FLAG_SORTANDFILTER,
        &input,
        &output,
    );
    listed
        .unwrap_or_default()
        .into_iter()
        .map(|activate| Candidate {
            name: friendly_name(&activate).unwrap_or_else(|| "encodeur sans nom".into()),
            activate,
            hardware,
        })
        .collect()
}

fn friendly_name(activate: &IMFActivate) -> Option<String> {
    let mut value = PWSTR::null();
    let mut length = 0u32;
    // SAFETY: string allocated by COM, copied then freed once.
    unsafe {
        activate
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut value, &mut length)
            .ok()?;
        let name = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        name
    }
}

/// Is the software "H264 Encoder MFT" installed? (Windows Server without
/// the "Media Foundation" component, N editions.) For tests; starts
/// COM and Media Foundation for the duration of the enumeration.
#[cfg(test)]
pub(in crate::share::windows) fn software_encoder_present() -> Result<bool, MediaError> {
    let _com = ComApartment::multithreaded()?;
    let media = MediaFoundation::start()?;
    Ok(!enumerate(media.api(), MFT_ENUM_FLAG_SYNCMFT, false).is_empty())
}

/// First encoder that accepts the size and bitrate: hardware first
/// if `choice` allows it. Refused ones are closed.
pub(super) fn open(
    api: Mfplat,
    choice: EncoderChoice,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<Mft, MediaError> {
    let mut candidates = Vec::new();
    if choice == EncoderChoice::HardwareFirst {
        candidates.extend(enumerate(api, MFT_ENUM_FLAG_HARDWARE, true));
    }
    candidates.extend(enumerate(api, MFT_ENUM_FLAG_SYNCMFT, false));
    let mut refused = Vec::new();
    for candidate in candidates {
        match configure(api, &candidate, size, target) {
            Ok((transform, codec, asynchronous)) => {
                return Ok(Mft {
                    transform,
                    codec,
                    activate: candidate.activate,
                    name: candidate.name,
                    hardware: candidate.hardware,
                    asynchronous,
                });
            }
            Err(error) => {
                refused.push(format!("{} : {error}", candidate.name));
                // SAFETY: closes the activated object (no effect if it was not
                // activated); it is not used afterwards.
                let _ = unsafe { candidate.activate.ShutdownObject() };
            }
        }
    }
    Err(MediaError::Unavailable(format!(
        "aucun encodeur H.264 utilisable ({})",
        if refused.is_empty() {
            "aucun installé".into()
        } else {
            refused.join(" ; ")
        }
    )))
}

/// Activates and sets up an encoder; returns the MFT, its `ICodecAPI` and whether it is
/// asynchronous.
fn configure(
    api: Mfplat,
    candidate: &Candidate,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<(IMFTransform, Option<ICodecAPI>, bool), MediaError> {
    // SAFETY: COM calls on a new MFT, in the thread that owns it;
    // complete media types, owned here.
    unsafe {
        let transform: IMFTransform = candidate
            .activate
            .ActivateObject()
            .map_err(failed("ActivateObject"))?;
        let attributes = transform.GetAttributes().ok();
        let asynchronous = attributes
            .as_ref()
            .and_then(|attributes| attributes.GetUINT32(&MF_TRANSFORM_ASYNC).ok())
            .is_some_and(|value| value != 0);
        if let Some(attributes) = &attributes {
            if asynchronous {
                attributes
                    .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
                    .map_err(failed("MF_TRANSFORM_ASYNC_UNLOCK"))?;
            }
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
        }
        let codec = transform.cast::<ICodecAPI>().ok();
        if let Some(codec) = &codec {
            apply_rate_settings(codec, target);
        }
        set_media_types(api, &transform, size, target)?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .and_then(|()| transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0))
            .map_err(failed("début du flux"))?;
        Ok((transform, codec, asynchronous))
    }
}

/// H.264 Baseline output, then NV12 input (in this order for an
/// encoder).
fn set_media_types(
    api: Mfplat,
    transform: &IMFTransform,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<(), MediaError> {
    let output = video_type(api, &MFVideoFormat_H264, size, target.frame_rate)?;
    let input = video_type(api, &MFVideoFormat_NV12, size, target.frame_rate)?;
    let rates = Rates::for_target(target, target.frame_rate);
    // SAFETY: new types owned here, set on a live MFT in the
    // thread that owns it.
    unsafe {
        output
            .SetUINT32(&MF_MT_AVG_BITRATE, rates.mean_bps)
            .and_then(|()| output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32))
            .map_err(failed("type de sortie"))?;
        transform
            .SetOutputType(0, &output, 0)
            .map_err(failed("SetOutputType (H.264 Baseline)"))?;
        // What the capture produces: BT.709, limited range.
        let _ = input.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        let _ = input.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
        transform
            .SetInputType(0, &input, 0)
            .map_err(failed("SetInputType (NV12)"))
    }
}

/// Constant bitrate, low latency, no B-frames nor close periodic
/// keyframe. The buffer size (`AVEncCommonBufferSize`) stays that of
/// the encoder: its unit is uncertain, and the pipeline already regulates
/// keyframes that are too big. Each refused setting is logged.
fn apply_rate_settings(codec: &ICodecAPI, target: EncoderTarget) {
    let settings = [
        (
            "RateControlMode",
            &CODECAPI_AVEncCommonRateControlMode,
            VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
        ),
        (
            "LowLatencyMode",
            &CODECAPI_AVLowLatencyMode,
            VARIANT::from(true),
        ),
        (
            "DefaultBPictureCount",
            &CODECAPI_AVEncMPVDefaultBPictureCount,
            VARIANT::from(0u32),
        ),
        (
            "GOPSize",
            &CODECAPI_AVEncMPVGOPSize,
            VARIANT::from(target.frame_rate.saturating_mul(GOP_SECONDS)),
        ),
    ];
    for (name, key, value) in settings {
        if !set_codec_value(codec, key, value) {
            tracing::debug!("setting {name} refused by the encoder");
        }
    }
    apply_rates(codec, Rates::for_target(target, target.frame_rate));
}

/// Average bitrate and maximum bitrate, applied on the fly. The maximum
/// (`AVEncCommonMaxBitRate`) is not accepted by all encoders: a
/// refusal is harmless. Returns `false` if the average bitrate is refused.
pub(super) fn apply_rates(codec: &ICodecAPI, rates: Rates) -> bool {
    if !set_codec_value(
        codec,
        &CODECAPI_AVEncCommonMaxBitRate,
        VARIANT::from(rates.max_bps),
    ) {
        tracing::debug!("maximum bitrate refused by the encoder");
    }
    set_codec_value(
        codec,
        &CODECAPI_AVEncCommonMeanBitRate,
        VARIANT::from(rates.mean_bps),
    )
}
