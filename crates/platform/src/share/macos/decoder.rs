//! Décodeur H.264 VideoToolbox : Annex B → NV12 ([`VideoFrame`]). Les SPS et
//! PPS d'une image clé (re)décrivent le flux ; une session existante est
//! gardée si elle accepte la nouvelle description. Synchrone : l'image
//! décodée est rendue par l'appel qui l'a soumise.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use disvoice_client_core::media::{MediaError, VideoDecoder, VideoFrame};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMSampleTimingInfo, CMTime,
    CMVideoFormatDescriptionCreateFromH264ParameterSets, kCMBlockBufferAssureMemoryNowFlag,
    kCMTimeInvalid,
};
use objc2_core_video::CVImageBuffer;
use objc2_video_toolbox::{
    VTDecodeFrameFlags, VTDecodeInfoFlags, VTDecompressionOutputCallbackRecord,
    VTDecompressionSession, kVTDecompressionPropertyKey_RealTime,
    kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder,
};

use super::cf::{self, Failure};
use super::{h264, nv12, pixels};

/// Image rendue par le rappel.
type Output = Result<VideoFrame, String>;

/// Session ouverte sur une description de flux.
struct Session {
    session: CFRetained<VTDecompressionSession>,
    outputs: Receiver<Output>,
    /// `Box<Sender<Output>>` lu par le rappel ; libéré après `invalidate`.
    context: *mut Sender<Output>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: session vivante. Après l'attente des images en cours puis
        // `Invalidate`, plus aucun rappel : le contexte est libéré une fois.
        unsafe {
            let _ = self.session.wait_for_asynchronous_frames();
            self.session.invalidate();
            drop(Box::from_raw(self.context));
        }
    }
}

/// Flux décrit : session, description et les SPS et PPS qui l'ont donnée.
/// Un seul `Option` pour les quatre : jamais de description sans session.
struct Stream {
    session: Session,
    format: CFRetained<CMFormatDescription>,
    sps: Vec<u8>,
    pps: Vec<u8>,
}

/// Décodeur VideoToolbox, ouvert à la première image clé.
pub(crate) struct VtDecoder {
    stream: Option<Stream>,
}

// SAFETY: objets CF à compteur atomique, utilisables depuis n'importe quel
// fil ; le décodeur n'est appelé que depuis un fil à la fois (`&mut self`).
unsafe impl Send for VtDecoder {}

/// Faut-il (re)décrire le flux pour ces SPS et PPS ? Oui sans flux en cours
/// (premier, ou lâché après une erreur) ou s'ils changent.
pub(crate) fn needs_description(current: Option<(&[u8], &[u8])>, sps: &[u8], pps: &[u8]) -> bool {
    current != Some((sps, pps))
}

impl VtDecoder {
    pub(crate) fn new() -> Self {
        Self { stream: None }
    }

    /// Nouvelle description du flux, si les jeux de paramètres changent.
    /// L'ancien flux est lâché d'abord : sur un échec, plus rien n'est
    /// décrit, et l'image clé suivante réessaie.
    fn describe(&mut self, sps: &[u8], pps: &[u8]) -> Result<(), Failure> {
        let current = self
            .stream
            .as_ref()
            .map(|stream| (stream.sps.as_slice(), stream.pps.as_slice()));
        if !needs_description(current, sps, pps) {
            return Ok(());
        }
        let previous = self.stream.take();
        let format = format_description(sps, pps)?;
        let accepts = |stream: &Stream| {
            // SAFETY: session et description vivantes pendant l'appel.
            unsafe {
                stream
                    .session
                    .session
                    .can_accept_format_description(&format)
            }
        };
        let session = match previous {
            Some(stream) if accepts(&stream) => stream.session,
            stale => {
                // L'ancienne session est fermée avant d'ouvrir la nouvelle.
                drop(stale);
                open(&format)?
            }
        };
        self.stream = Some(Stream {
            session,
            format,
            sps: sps.to_vec(),
            pps: pps.to_vec(),
        });
        Ok(())
    }

    /// Met la session hors d'usage sans la lâcher, comme le ferait le
    /// système (tests).
    #[cfg(test)]
    pub(crate) fn break_session(&self) {
        if let Some(stream) = &self.stream {
            // SAFETY: session vivante ; `Invalidate` peut être rappelé par
            // le `Drop`, qui ignore alors l'erreur de l'attente.
            unsafe { stream.session.session.invalidate() };
        }
    }
}

impl VideoDecoder for VtDecoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let unit = h264::annex_b_to_avcc(data)?;
        if let (Some(sps), Some(pps)) = (unit.sps, unit.pps) {
            self.describe(sps, pps)?;
        }
        let Some(stream) = &self.stream else {
            return Err(MediaError::Codec(
                "image reçue avant la première image clé".into(),
            ));
        };
        if unit.avcc.is_empty() {
            return Ok(None);
        }
        let result = decode_on(stream, &unit.avcc);
        if result.is_err() {
            // Session peut-être hors d'usage, ou données illisibles : le
            // flux reprend à l'image clé suivante, sur une session neuve. Sa
            // file de sorties part avec elle : aucun reste n'est rendu plus
            // tard pour une autre image.
            self.stream = None;
        }
        result
    }
}

/// Décode une image AVCC et attend sa sortie.
fn decode_on(stream: &Stream, avcc: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
    let sample = sample_buffer(avcc, &stream.format)?;
    let session = &stream.session;
    let mut info = VTDecodeInfoFlags::empty();
    // SAFETY: session et échantillon vivants. Sans décodage asynchrone,
    // le rappel est appelé avant le retour ; l'attente qui suit le garantit.
    let status = unsafe {
        let status = session.session.decode_frame(
            &sample,
            VTDecodeFrameFlags::empty(),
            std::ptr::null_mut(),
            &mut info,
        );
        let _ = session.session.wait_for_asynchronous_frames();
        status
    };
    cf::check("VTDecompressionSessionDecodeFrame", status)?;
    // Une sortie au plus par image ; un appel en erreur lâche la session et
    // sa file (`decode`) : ce qui est là vient de cette image.
    match session.outputs.try_recv().ok() {
        Some(Ok(frame)) => Ok(Some(frame)),
        Some(Err(message)) => Err(MediaError::Codec(message)),
        None => Ok(None),
    }
}

/// Description d'un flux H.264 à partir de son SPS et de son PPS.
fn format_description(sps: &[u8], pps: &[u8]) -> Result<CFRetained<CMFormatDescription>, Failure> {
    let pointers = [sps, pps].map(|set| NonNull::from(set).cast::<u8>());
    let sizes = [sps.len(), pps.len()];
    let mut out: *const CMFormatDescription = std::ptr::null();
    // SAFETY: deux pointeurs et deux tailles valides pendant l'appel ;
    // `out` reçoit une description retenue (+1).
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromH264ParameterSets(
            None,
            2,
            NonNull::from(&pointers).cast(),
            NonNull::from(&sizes).cast(),
            h264::AVCC_LENGTH_BYTES as i32,
            NonNull::from(&mut out),
        )
    };
    let pointer = NonNull::new(out.cast_mut())
        .filter(|_| status == 0)
        .ok_or(Failure {
            call: "CMVideoFormatDescriptionCreateFromH264ParameterSets",
            status,
        })?;
    // SAFETY: description rendue retenue (+1) par une fonction « Create ».
    Ok(unsafe { CFRetained::from_raw(pointer) })
}

/// Ouvre une session de décompression qui rend du NV12 (`420v` ou `420f`,
/// au choix du décodeur, pour éviter une conversion).
fn open(format: &CMFormatDescription) -> Result<Session, Failure> {
    // SAFETY: constante `CFStringRef` exportée par VideoToolbox.
    let hardware = unsafe { kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder };
    let specification: CFRetained<CFDictionary<CFString, CFType>> =
        CFDictionary::from_slices(&[hardware], &[cf::cf_bool(true)]);
    let destination =
        cf::nv12_attributes(&[nv12::FORMAT_VIDEO_RANGE, nv12::FORMAT_FULL_RANGE], None);
    let (sender, outputs) = channel();
    let context = Box::into_raw(Box::new(sender));
    let record = VTDecompressionOutputCallbackRecord {
        decompressionOutputCallback: Some(decompression_output),
        decompressionOutputRefCon: context.cast(),
    };
    let mut out: *mut VTDecompressionSession = std::ptr::null_mut();
    // SAFETY: arguments vivants pendant l'appel ; `context` vit jusqu'au
    // `Drop` de la session, après `invalidate` ; `out` reçoit +1.
    let status = unsafe {
        VTDecompressionSession::create(
            None,
            format,
            Some(specification.as_ref()),
            Some(destination.as_ref()),
            &record,
            NonNull::from(&mut out),
        )
    };
    let Some(pointer) = NonNull::new(out).filter(|_| status == 0) else {
        // SAFETY: aucune session créée : le contexte est à nous seuls.
        drop(unsafe { Box::from_raw(context) });
        return Err(Failure {
            call: "VTDecompressionSessionCreate",
            status,
        });
    };
    let session = Session {
        // SAFETY: session rendue retenue (+1) par une fonction « Create ».
        session: unsafe { CFRetained::from_raw(pointer) },
        outputs,
        context,
    };
    // SAFETY: session de décompression vivante ; clé constante de
    // VideoToolbox, qui attend un booléen.
    unsafe {
        cf::set_property(
            &session.session,
            kVTDecompressionPropertyKey_RealTime,
            cf::cf_bool(true),
        )?;
    }
    Ok(session)
}

/// Échantillon CoreMedia d'une image AVCC (données copiées).
fn sample_buffer(
    avcc: &[u8],
    format: &CMFormatDescription,
) -> Result<CFRetained<CMSampleBuffer>, Failure> {
    let len = avcc.len();
    let block = block_buffer(avcc)?;
    // SAFETY: lecture d'une constante de CoreMedia.
    let invalid: CMTime = unsafe { kCMTimeInvalid };
    let timing = CMSampleTimingInfo {
        duration: invalid,
        presentationTimeStamp: invalid,
        decodeTimeStamp: invalid,
    };
    let mut sample: *mut CMSampleBuffer = std::ptr::null_mut();
    // SAFETY: un échantillon, une entrée de temps, une taille, tous vivants
    // pendant l'appel ; `sample` reçoit +1.
    let status = unsafe {
        CMSampleBuffer::create_ready(
            None,
            Some(&block),
            Some(format),
            1,
            1,
            &timing,
            1,
            &len,
            NonNull::from(&mut sample),
        )
    };
    let sample = NonNull::new(sample)
        .filter(|_| status == 0)
        .ok_or(Failure {
            call: "CMSampleBufferCreateReady",
            status,
        })?;
    // SAFETY: échantillon rendu retenu (+1) par une fonction « Create ».
    Ok(unsafe { CFRetained::from_raw(sample) })
}

/// Bloc CoreMedia qui contient une copie de `avcc`.
fn block_buffer(avcc: &[u8]) -> Result<CFRetained<CMBlockBuffer>, Failure> {
    let len = avcc.len();
    let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
    // SAFETY: bloc de `len` octets alloué par CoreMedia ; `block` reçoit +1.
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            std::ptr::null_mut(),
            len,
            None,
            std::ptr::null(),
            0,
            len,
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        )
    };
    let block = NonNull::new(block).filter(|_| status == 0).ok_or(Failure {
        call: "CMBlockBufferCreateWithMemoryBlock",
        status,
    })?;
    // SAFETY: bloc rendu retenu (+1) par une fonction « Create ».
    let block = unsafe { CFRetained::from_raw(block) };
    // SAFETY: `avcc` fait `len` octets, le bloc aussi ; copie seulement.
    let status =
        unsafe { CMBlockBuffer::replace_data_bytes(NonNull::from(avcc).cast(), &block, 0, len) };
    cf::check("CMBlockBufferReplaceDataBytes", status)?;
    Ok(block)
}

/// Rappel de sortie de VideoToolbox.
///
/// # Safety
///
/// Appelé par VideoToolbox seulement : `context` est le `Box<Sender>` de la
/// session (libéré après `invalidate`), `image` est nul ou prêté (+0)
/// pendant l'appel.
unsafe extern "C-unwind" fn decompression_output(
    context: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _pts: CMTime,
    _duration: CMTime,
) {
    // SAFETY: voir « Safety » ci-dessus.
    let sender = unsafe { &*context.cast::<Sender<Output>>() };
    if flags.contains(VTDecodeInfoFlags::FrameDropped) {
        return;
    }
    let output = match NonNull::new(image) {
        // SAFETY: image non nulle, prêtée pendant l'appel ; copiée aussitôt.
        Some(image) if status == 0 => pixels::read_frame(unsafe { image.as_ref() }, Duration::ZERO)
            .map_err(|error| error.to_string()),
        _ => Err(format!("décodage : statut {status}")),
    };
    let _ = sender.send(output);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_is_described_again_unless_nothing_changed() {
        let (sps, pps) = ([0x67, 0x42].as_slice(), [0x68].as_slice());
        // Premier flux, ou flux lâché après une erreur.
        assert!(needs_description(None, sps, pps));
        assert!(!needs_description(Some((sps, pps)), sps, pps));
        assert!(needs_description(Some((sps, pps)), &[0x67, 0x4d], pps));
        assert!(needs_description(Some((sps, pps)), sps, &[0x68, 0x01]));
    }
}
