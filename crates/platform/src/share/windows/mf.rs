//! Outils communs aux MFT de Media Foundation (encodeur et décodeur) :
//! types de média, échantillons en mémoire, lecture des sorties. Appelés
//! seulement depuis le fil COM qui possède le MFT ([`super::com::Worker`]).

use std::mem::ManuallyDrop;
use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError};
use windows::Win32::Media::MediaFoundation::{
    ICodecAPI, IMFMediaType, IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFVideoInterlace_Progressive,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::GUID;

use super::com::failed;

/// Unités de Media Foundation par seconde (100 ns).
const TICKS_PER_SECOND: u64 = 10_000_000;

/// Deux `u32` dans un `u64` (taille, fréquence d'un type de média).
pub(super) fn pack(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// Instant en unités de 100 ns.
pub(super) fn to_ticks(time: Duration) -> i64 {
    i64::try_from(time.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// Instant depuis des unités de 100 ns (négatif : zéro).
pub(super) fn from_ticks(ticks: i64) -> Duration {
    Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(100))
}

/// Durée d'une image à `frame_rate` images par seconde, en 100 ns.
pub(super) fn frame_ticks(frame_rate: u32) -> i64 {
    (TICKS_PER_SECOND / u64::from(frame_rate.max(1))) as i64
}

/// Type vidéo : `subtype` (NV12, H.264), taille et fréquence, progressif.
pub(super) fn video_type(
    subtype: &GUID,
    size: FrameSize,
    frame_rate: u32,
) -> Result<IMFMediaType, MediaError> {
    // SAFETY: type de média neuf, possédé ici ; attributs et valeurs du
    // type attendu par chaque clé.
    unsafe {
        let media_type = MFCreateMediaType().map_err(failed("MFCreateMediaType"))?;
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

/// Échantillon en mémoire qui contient une copie de `data`.
pub(super) fn memory_sample(
    data: &[u8],
    time: i64,
    duration: i64,
) -> Result<IMFSample, MediaError> {
    let length = u32::try_from(data.len())
        .map_err(|_| MediaError::InvalidFrame("échantillon trop grand"))?;
    // SAFETY: tampon neuf d'au moins `length` octets, verrouillé pendant la
    // copie de `length` octets puis déverrouillé ; l'échantillon retient le
    // tampon.
    unsafe {
        let buffer = MFCreateMemoryBuffer(length).map_err(failed("MFCreateMemoryBuffer"))?;
        let mut target = std::ptr::null_mut();
        buffer
            .Lock(&mut target, None, None)
            .map_err(failed("IMFMediaBuffer::Lock"))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
        buffer.Unlock().map_err(failed("IMFMediaBuffer::Unlock"))?;
        buffer
            .SetCurrentLength(length)
            .map_err(failed("SetCurrentLength"))?;
        let sample = MFCreateSample().map_err(failed("MFCreateSample"))?;
        sample
            .AddBuffer(&buffer)
            .and_then(|()| sample.SetSampleTime(time))
            .and_then(|()| sample.SetSampleDuration(duration))
            .map_err(failed("échantillon"))?;
        Ok(sample)
    }
}

/// Résultat d'un `ProcessOutput`.
pub(super) enum Output {
    /// Une sortie prête.
    Sample(IMFSample),
    /// Le MFT attend d'autres entrées.
    NeedMoreInput,
    /// Le type de sortie a changé : à renégocier avant de relire.
    StreamChange,
}

/// Un appel à `ProcessOutput` sur le flux 0, avec notre échantillon si le
/// MFT ne fournit pas les siens.
pub(super) fn process_output(transform: &IMFTransform) -> Result<Output, MediaError> {
    // SAFETY: la structure de sortie est possédée ici ; ses deux champs
    // `ManuallyDrop` sont repris (donc libérés une fois) juste après
    // l'appel, que le MFT ait rempli notre échantillon ou fourni le sien.
    unsafe {
        let info = transform
            .GetOutputStreamInfo(0)
            .map_err(failed("GetOutputStreamInfo"))?;
        let provided =
            (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        let ours = if info.dwFlags & provided != 0 {
            None
        } else {
            let buffer =
                MFCreateMemoryBuffer(info.cbSize.max(1)).map_err(failed("MFCreateMemoryBuffer"))?;
            let sample = MFCreateSample().map_err(failed("MFCreateSample"))?;
            sample.AddBuffer(&buffer).map_err(failed("AddBuffer"))?;
            Some(sample)
        };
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

/// Octets d'un échantillon (tampons mis bout à bout) et son instant.
pub(super) fn sample_bytes(sample: &IMFSample) -> Result<(Vec<u8>, i64), MediaError> {
    // SAFETY: tampon contigu verrouillé pendant la copie de `length`
    // octets, la longueur courante rendue par le verrou lui-même.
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

/// Valeur d'un attribut « blob » (en-tête de séquence), si présent.
pub(super) fn blob(media_type: &IMFMediaType, key: &GUID) -> Option<Vec<u8>> {
    // SAFETY: tampon de la taille annoncée par `GetBlobSize`, rempli par
    // `GetBlob` qui ne dépasse pas la tranche donnée.
    unsafe {
        let size = media_type.GetBlobSize(key).ok()?;
        let mut data = vec![0u8; size as usize];
        media_type.GetBlob(key, &mut data, None).ok()?;
        Some(data)
    }
}

/// Règle une propriété du codec ; rend `false` s'il la refuse (les
/// encodeurs n'acceptent pas tous les mêmes).
pub(super) fn set_codec_value(codec: &ICodecAPI, key: &GUID, value: VARIANT) -> bool {
    // SAFETY: clé et VARIANT valides pendant l'appel ; le VARIANT reste
    // possédé ici (le codec en copie la valeur).
    unsafe { codec.SetValue(key, &value) }.is_ok()
}
