//! Choix et réglage du MFT encodeur H.264 : énumération (matériel puis
//! logiciel), activation, réglages de débit et de latence, types d'entrée
//! (NV12 en mémoire) et de sortie (H.264 Baseline).

use disvoice_client_core::media::{EncoderTarget, FrameSize, MediaError};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode,
    ICodecAPI, IMFActivate, IMFTransform, MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_MPEG2_PROFILE,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MF_TRANSFORM_ASYNC, MF_TRANSFORM_ASYNC_UNLOCK,
    MFMediaType_Video, MFNominalRange_16_235, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT,
    MFT_FRIENDLY_NAME_Attribute, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_H264,
    MFVideoFormat_NV12, MFVideoTransferMatrix_BT709, eAVEncCommonRateControlMode_CBR,
    eAVEncH264VProfile_Base,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Interface as _, PWSTR};

use super::super::com::failed;
#[cfg(test)]
use super::super::com::{ComApartment, MediaFoundation};
use super::super::mf::{set_codec_value, video_type};
use super::EncoderChoice;

/// Images entre deux images clés imposées par l'encodeur : une minute.
/// La chaîne demande les autres (spectateur qui arrive, perte).
const GOP_SECONDS: u32 = 60;

/// MFT encodeur activé et réglé.
pub(super) struct Mft {
    pub(super) transform: IMFTransform,
    pub(super) codec: Option<ICodecAPI>,
    /// Objet d'activation, fermé (`ShutdownObject`) après le MFT.
    pub(super) activate: IMFActivate,
    pub(super) name: String,
    pub(super) hardware: bool,
    /// MFT asynchrone (encodeurs matériels) : piloté par ses événements.
    pub(super) asynchronous: bool,
}

/// Un encodeur trouvé, pas encore activé.
struct Candidate {
    activate: IMFActivate,
    name: String,
    hardware: bool,
}

/// Encodeurs H.264 NV12 → H.264 du système, pour `flags`.
fn enumerate(flags: MFT_ENUM_FLAG, hardware: bool) -> Vec<Candidate> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    let mut found = Vec::new();
    // SAFETY: le tableau rendu (alloué par COM) contient `count` pointeurs
    // retenus ; chacun est repris une fois (`take`, sa libération nous
    // revient), puis le tableau lui-même est libéré par `CoTaskMemFree`.
    unsafe {
        let listed = MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        );
        if listed.is_err() || list.is_null() {
            return found;
        }
        for index in 0..count as usize {
            if let Some(activate) = (*list.add(index)).take() {
                let name = friendly_name(&activate).unwrap_or_else(|| "encodeur sans nom".into());
                found.push(Candidate {
                    activate,
                    name,
                    hardware,
                });
            }
        }
        CoTaskMemFree(Some(list.cast_const().cast()));
    }
    found
}

fn friendly_name(activate: &IMFActivate) -> Option<String> {
    let mut value = PWSTR::null();
    let mut length = 0u32;
    // SAFETY: chaîne allouée par COM, copiée puis libérée une fois.
    unsafe {
        activate
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut value, &mut length)
            .ok()?;
        let name = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        name
    }
}

/// Le « H264 Encoder MFT » logiciel est-il installé ? (Windows Server sans
/// le composant « Media Foundation », éditions N.) Pour les tests ; démarre
/// COM et Media Foundation le temps de l'énumération.
#[cfg(test)]
pub(in crate::share::windows) fn software_encoder_present() -> Result<bool, MediaError> {
    let _com = ComApartment::multithreaded()?;
    let _media = MediaFoundation::start()?;
    Ok(!enumerate(MFT_ENUM_FLAG_SYNCMFT, false).is_empty())
}

/// Premier encodeur qui accepte la taille et le débit : matériel d'abord
/// si `choice` le permet. Les refusés sont fermés.
pub(super) fn open(
    choice: EncoderChoice,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<Mft, MediaError> {
    let mut candidates = Vec::new();
    if choice == EncoderChoice::HardwareFirst {
        candidates.extend(enumerate(MFT_ENUM_FLAG_HARDWARE, true));
    }
    candidates.extend(enumerate(MFT_ENUM_FLAG_SYNCMFT, false));
    let mut refused = Vec::new();
    for candidate in candidates {
        match configure(&candidate, size, target) {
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
                // SAFETY: ferme l'objet activé (sans effet s'il ne l'a pas
                // été) ; il n'est plus utilisé ensuite.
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

/// Active et règle un encodeur ; rend le MFT, son `ICodecAPI` et s'il est
/// asynchrone.
fn configure(
    candidate: &Candidate,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<(IMFTransform, Option<ICodecAPI>, bool), MediaError> {
    // SAFETY: appels COM sur un MFT neuf, dans le fil qui le possède ;
    // types de média complets, possédés ici.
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
        set_media_types(&transform, size, target)?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .and_then(|()| transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0))
            .map_err(failed("début du flux"))?;
        Ok((transform, codec, asynchronous))
    }
}

/// Sortie H.264 Baseline, puis entrée NV12 (dans cet ordre pour un
/// encodeur).
fn set_media_types(
    transform: &IMFTransform,
    size: FrameSize,
    target: EncoderTarget,
) -> Result<(), MediaError> {
    let output = video_type(&MFVideoFormat_H264, size, target.frame_rate)?;
    let input = video_type(&MFVideoFormat_NV12, size, target.frame_rate)?;
    // SAFETY: types neufs possédés ici, réglés sur un MFT vivant dans le
    // fil qui le possède.
    unsafe {
        output
            .SetUINT32(&MF_MT_AVG_BITRATE, bits_per_second(target.bitrate_kbps))
            .and_then(|()| output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32))
            .map_err(failed("type de sortie"))?;
        transform
            .SetOutputType(0, &output, 0)
            .map_err(failed("SetOutputType (H.264 Baseline)"))?;
        // Ce que produit la capture : BT.709, plage limitée.
        let _ = input.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        let _ = input.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
        transform
            .SetInputType(0, &input, 0)
            .map_err(failed("SetInputType (NV12)"))
    }
}

/// kbit/s → bit/s, sans débordement.
fn bits_per_second(kbps: u32) -> u32 {
    kbps.saturating_mul(1000)
}

/// Débit constant, faible latence, ni image B ni image clé périodique
/// rapprochée. La taille du tampon (`AVEncCommonBufferSize`) reste celle de
/// l'encodeur : son unité n'est pas sûre, et la chaîne régule déjà les
/// images clés trop grosses. Chaque réglage refusé est journalisé.
fn apply_rate_settings(codec: &ICodecAPI, target: EncoderTarget) {
    let bits = bits_per_second(target.bitrate_kbps);
    let settings = [
        (
            "RateControlMode",
            &CODECAPI_AVEncCommonRateControlMode,
            VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
        ),
        (
            "MeanBitRate",
            &CODECAPI_AVEncCommonMeanBitRate,
            VARIANT::from(bits),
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
            tracing::debug!("réglage {name} refusé par l'encodeur");
        }
    }
}

/// Nouveau débit moyen, pris en compte à chaud.
pub(super) fn apply_bitrate(codec: &ICodecAPI, kbps: u32) -> bool {
    set_codec_value(
        codec,
        &CODECAPI_AVEncCommonMeanBitRate,
        VARIANT::from(bits_per_second(kbps)),
    )
}
