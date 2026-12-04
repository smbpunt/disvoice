//! Encodeur H.264 VideoToolbox : profil Constrained Baseline (`42e01f` côté
//! SDP), sans image B, temps réel, régulation normale du débit (T20 : la
//! régulation faible latence jette des images au-delà du débit visé).
//! Image clé seulement à la demande. Sortie AVCC convertie en Annex B, SPS
//! et PPS devant chaque IDR.
//!
//! Synchrone : chaque image est attendue (`CompleteFrames`) avant de rendre
//! la main, ce qui garde l'ordre de sortie égal à l'ordre d'entrée.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, VideoEncoder,
    VideoFrame,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMSampleBuffer, kCMTimeInvalid, kCMVideoCodecType_H264};
use objc2_core_video::{CVPixelBuffer, CVPixelBufferPool};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, kVTCompressionPropertyKey_AllowFrameReordering,
    kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_DataRateLimits,
    kVTCompressionPropertyKey_ExpectedFrameRate, kVTCompressionPropertyKey_MaxKeyFrameInterval,
    kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_RealTime, kVTEncodeFrameOptionKey_ForceKeyFrame,
    kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel,
    kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder,
};

use super::cf::{self, Failure};
use super::{encoded, nv12, pixels};

/// Ce que le rappel de sortie rend pour une image.
enum Output {
    /// Image encodée, en Annex B.
    Frame { data: Vec<u8>, keyframe: bool },
    /// Image sautée par la régulation du débit.
    Dropped,
    /// Erreur de l'encodeur ou de la conversion.
    Failed(String),
}

/// Session ouverte pour une taille et une plage données.
struct Session {
    session: CFRetained<VTCompressionSession>,
    size: FrameSize,
    range: ColorRange,
    outputs: Receiver<Output>,
    /// `Box<Sender<Output>>` lu par le rappel ; libéré après `invalidate`.
    context: *mut Sender<Output>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: session vivante. `CompleteFrames` rend toutes les images en
        // cours, puis `Invalidate` garantit qu'aucun rappel ne suit : le
        // contexte peut alors être libéré, une seule fois.
        unsafe {
            let _ = self.session.complete_frames(kCMTimeInvalid);
            self.session.invalidate();
            drop(Box::from_raw(self.context));
        }
    }
}

/// Encodeur VideoToolbox, ouvert à la première image et rouvert quand la
/// taille ou la plage change.
pub(crate) struct VtEncoder {
    session: Option<Session>,
    target: EncoderTarget,
    /// Dernier instant passé à l'encodeur, qui les veut croissants.
    last_pts: Option<Duration>,
}

// SAFETY: la session VideoToolbox est un objet CF à compteur atomique,
// utilisable depuis n'importe quel fil ; l'encodeur n'est appelé que depuis
// un fil à la fois (`&mut self`). Le contexte (`Sender`) est `Send`.
unsafe impl Send for VtEncoder {}

impl VtEncoder {
    pub(crate) fn new() -> Self {
        Self {
            session: None,
            target: EncoderTarget {
                bitrate_kbps: 4_000,
                max_bitrate_kbps: 6_000,
                frame_rate: 30,
            },
            last_pts: None,
        }
    }

    /// Session pour cette image, ouverte ou rouverte au besoin.
    fn session_for(&mut self, frame: &VideoFrame) -> Result<&Session, Failure> {
        let session = match self.session.take() {
            Some(current) if current.size == frame.size() && current.range == frame.range() => {
                current
            }
            stale => {
                // L'ancienne session est fermée avant d'ouvrir la nouvelle.
                drop(stale);
                let session = open(frame.size(), frame.range())?;
                apply_target(&session.session, self.target)?;
                session
            }
        };
        Ok(self.session.insert(session))
    }

    /// Encode une image sur la session voulue.
    fn encode_at(
        &mut self,
        frame: &VideoFrame,
        pts: Duration,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let session = self.session_for(frame)?;
        let buffer = pool_buffer(&session.session)?;
        pixels::write_frame(frame, &buffer)?;
        submit(&session.session, &buffer, pts, wanted == FrameKind::Key)?;
        // Une sortie par image soumise, déjà rendue par `CompleteFrames`. Un
        // appel en erreur lâche la session et sa file (`encode`) : ce qui est
        // là vient de cette image.
        match session.outputs.try_recv().ok() {
            Some(Output::Frame { data, keyframe }) => {
                let kind = if keyframe {
                    FrameKind::Key
                } else {
                    FrameKind::Delta
                };
                EncodedFrame::new(data, kind, frame.timestamp()).map(Some)
            }
            Some(Output::Dropped) | None => Ok(None),
            Some(Output::Failed(message)) => Err(MediaError::Codec(message)),
        }
    }

    /// Met la session hors d'usage sans la lâcher, comme le ferait le
    /// système (tests).
    #[cfg(test)]
    pub(crate) fn break_session(&self) {
        if let Some(session) = &self.session {
            // SAFETY: session vivante ; `Invalidate` peut être rappelé par
            // le `Drop`, qui ignore alors l'erreur de `CompleteFrames`.
            unsafe { session.session.invalidate() };
        }
    }
}

impl VideoEncoder for VtEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let pts = next_pts(self.last_pts, frame.timestamp());
        self.last_pts = Some(pts);
        let result = self.encode_at(frame, pts, wanted);
        if result.is_err() {
            // Session peut-être hors d'usage (`kVTInvalidSessionErr`…) : la
            // suivante est rouverte et repart sur une image clé. Sa file de
            // sorties part avec elle : aucun reste d'un appel en erreur ne
            // peut être rendu pour une image suivante.
            self.session = None;
        }
        result
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.target = target;
        if let Some(session) = &self.session {
            apply_target(&session.session, target)?;
        }
        Ok(())
    }
}

/// Instant à donner à l'encodeur : celui de l'image, ou une microseconde
/// après le précédent s'il ne croît pas (VideoToolbox les veut croissants).
pub(crate) fn next_pts(last: Option<Duration>, timestamp: Duration) -> Duration {
    match last {
        Some(last) if timestamp <= last => last + Duration::from_micros(1),
        _ => timestamp,
    }
}

/// L'encodeur H.264 s'ouvre-t-il sur cette machine ? (tests)
#[cfg(test)]
pub(crate) fn probe(size: FrameSize) -> Result<(), Failure> {
    open(size, ColorRange::Full).map(drop)
}

/// Ouvre une session de compression.
fn open(size: FrameSize, range: ColorRange) -> Result<Session, Failure> {
    // SAFETY: constante `CFStringRef` exportée par VideoToolbox.
    let hardware = unsafe { kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder };
    // Matériel de préférence, logiciel accepté (machine virtuelle).
    let specification: CFRetained<CFDictionary<CFString, CFType>> =
        CFDictionary::from_slices(&[hardware], &[cf::cf_bool(true)]);
    let source = cf::nv12_attributes(&[nv12::format_of(range)], Some(size));
    let (sender, outputs) = channel();
    let context = Box::into_raw(Box::new(sender));
    let mut out: *mut VTCompressionSession = std::ptr::null_mut();
    // SAFETY: dictionnaires CF valides ; `context` vit jusqu'au `Drop` de la
    // session, après `invalidate` ; `out` reçoit une session retenue (+1).
    let status = unsafe {
        VTCompressionSession::create(
            None,
            size.width() as i32,
            size.height() as i32,
            kCMVideoCodecType_H264,
            Some(specification.as_ref()),
            Some(source.as_ref()),
            None,
            Some(compression_output),
            context.cast(),
            NonNull::from(&mut out),
        )
    };
    let Some(pointer) = NonNull::new(out).filter(|_| status == 0) else {
        // SAFETY: aucune session n'a été créée : le contexte est à nous seuls.
        drop(unsafe { Box::from_raw(context) });
        return Err(Failure {
            call: "VTCompressionSessionCreate",
            status,
        });
    };
    let session = Session {
        // SAFETY: session rendue retenue (+1) par une fonction « Create ».
        session: unsafe { CFRetained::from_raw(pointer) },
        size,
        range,
        outputs,
        context,
    };
    configure(&session.session)?;
    Ok(session)
}

/// Réglages fixes : temps réel, sans réordonnancement, Constrained Baseline.
fn configure(session: &VTCompressionSession) -> Result<(), Failure> {
    let target: &CFType = session;
    // SAFETY: tout le bloc porte sur une session de compression vivante :
    // les clés sont des constantes `CFStringRef` de VideoToolbox, chaque
    // valeur a le type que sa clé attend (booléen, chaîne de profil, nombre),
    // et `PrepareToEncodeFrames` ne demande qu'une session valide.
    unsafe {
        cf::set_property(
            target,
            kVTCompressionPropertyKey_RealTime,
            cf::cf_bool(true),
        )?;
        cf::set_property(
            target,
            kVTCompressionPropertyKey_AllowFrameReordering,
            cf::cf_bool(false),
        )?;
        // Profil Constrained Baseline (42e0) : le niveau, lui, suit la taille
        // (4.0 ou plus en 1080p) alors que le SDP annonce 42e01f (3.1). Fixer
        // 3.1 plafonnerait à 720p ; les décodeurs (VideoToolbox, Media
        // Foundation) ne refusent pas un niveau plus haut qu'annoncé.
        cf::set_property(
            target,
            kVTCompressionPropertyKey_ProfileLevel,
            kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel,
        )?;
        // Pas d'image clé périodique : la chaîne les demande quand un
        // spectateur en a besoin. Zéro (« sans limite ») ne suffit pas :
        // VideoToolbox en met alors une 30 images après chaque image clé.
        let frames = CFNumber::new_i32(i32::MAX);
        let seconds = CFNumber::new_f64(1.0e9);
        cf::set_property(
            target,
            kVTCompressionPropertyKey_MaxKeyFrameInterval,
            &frames,
        )?;
        cf::set_property(
            target,
            kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
            &seconds,
        )?;
        cf::check("PrepareToEncodeFrames", session.prepare_to_encode_frames())
    }
}

/// Débit moyen, débit de pointe sur une seconde et rythme attendu.
fn apply_target(session: &VTCompressionSession, target: EncoderTarget) -> Result<(), Failure> {
    let average = CFNumber::new_i64(i64::from(target.bitrate_kbps) * 1_000);
    let peak_bytes = CFNumber::new_i64(i64::from(target.max_bitrate_kbps) * 1_000 / 8);
    let one_second = CFNumber::new_f64(1.0);
    let limits = CFArray::<CFType>::from_objects(&[&*peak_bytes as &CFType, &*one_second]);
    let rate = CFNumber::new_i64(i64::from(target.frame_rate));
    let session: &CFType = session;
    // SAFETY: session de compression vivante ; clés constantes de
    // VideoToolbox ; nombres pour les débits et le rythme, tableau
    // [octets, secondes] pour `DataRateLimits`.
    unsafe {
        cf::set_property(session, kVTCompressionPropertyKey_AverageBitRate, &average)?;
        cf::set_property(session, kVTCompressionPropertyKey_DataRateLimits, &limits)?;
        cf::set_property(session, kVTCompressionPropertyKey_ExpectedFrameRate, &rate)
    }
}

/// Tampon source pris dans le pool de la session (pas de copie de plus).
fn pool_buffer(session: &VTCompressionSession) -> Result<CFRetained<CVPixelBuffer>, Failure> {
    // SAFETY: session vivante ; le pool rendu est retenu.
    let pool = unsafe { session.pixel_buffer_pool() }.ok_or(Failure {
        call: "VTCompressionSessionGetPixelBufferPool",
        status: -1,
    })?;
    let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
    // SAFETY: pool vivant ; `out` reçoit un tampon retenu (+1).
    let status =
        unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut out)) };
    let pointer = NonNull::new(out).filter(|_| status == 0).ok_or(Failure {
        call: "CVPixelBufferPoolCreatePixelBuffer",
        status,
    })?;
    // SAFETY: tampon rendu retenu (+1) par une fonction « Create ».
    Ok(unsafe { CFRetained::from_raw(pointer) })
}

/// Soumet une image et attend sa sortie.
fn submit(
    session: &VTCompressionSession,
    buffer: &CVPixelBuffer,
    pts: Duration,
    keyframe: bool,
) -> Result<(), Failure> {
    let options: Option<CFRetained<CFDictionary<CFString, CFType>>> = keyframe.then(|| {
        // SAFETY: constante `CFStringRef` exportée par VideoToolbox.
        let key = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
        CFDictionary::from_slices(&[key], &[cf::cf_bool(true)])
    });
    let time = cf::cm_time(pts);
    let mut flags = VTEncodeInfoFlags::empty();
    // SAFETY: session, tampon et options vivants pendant l'appel ;
    // l'encodeur retient le tampon s'il le garde. Pas de référence par
    // image (`source_frame_refcon` nul).
    let status = unsafe {
        session.encode_frame(
            buffer,
            time,
            kCMTimeInvalid,
            options.as_deref().map(AsRef::as_ref),
            std::ptr::null_mut(),
            &mut flags,
        )
    };
    cf::check("VTCompressionSessionEncodeFrame", status)?;
    // SAFETY: session vivante ; rend la main quand l'image est sortie.
    let status = unsafe { session.complete_frames(time) };
    cf::check("VTCompressionSessionCompleteFrames", status)
}

/// Rappel de sortie de VideoToolbox.
///
/// # Safety
///
/// Appelé par VideoToolbox seulement : `context` est le `Box<Sender>` de la
/// session (libéré après `invalidate`), `sample` est nul ou prêté (+0)
/// pendant l'appel.
unsafe extern "C-unwind" fn compression_output(
    context: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    // SAFETY: voir « Safety » ci-dessus.
    let sender = unsafe { &*context.cast::<Sender<Output>>() };
    let output = if status != 0 {
        Output::Failed(format!("encodage : statut {status}"))
    } else if flags.contains(VTEncodeInfoFlags::FrameDropped) || sample.is_null() {
        Output::Dropped
    } else {
        // SAFETY: tampon non nul, prêté pendant l'appel.
        match encoded::to_annex_b(unsafe { &*sample }) {
            Ok((data, keyframe)) => Output::Frame { data, keyframe },
            Err(error) => Output::Failed(error.to_string()),
        }
    };
    let _ = sender.send(output);
}
