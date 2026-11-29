//! VideoToolbox H.264 pour les exemples T20 (jetable) : encodeur sans images
//! B, décodeur, et passage par des octets comme sur le réseau.
//!
//! L'encodeur rend chaque image en octets AVCC (NAL précédées de leur
//! longueur sur 4 octets) plus les jeux de paramètres (SPS, PPS) des images
//! clés. Le décodeur reconstruit un `CMSampleBuffer` à partir de ces seuls
//! octets : rien ne passe de l'encodeur au décodeur que ce qui passera par
//! le réseau. Chaque tranche est analysée (type de tranche dans l'en-tête)
//! pour prouver l'absence d'images B, en plus du contrôle PTS = DTS.

#![allow(dead_code)]

use std::ffi::c_void;
use std::ptr::NonNull;

use anyhow::{Context as _, bail, ensure};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMSampleTimingInfo, CMTime,
    CMVideoFormatDescriptionCreateFromH264ParameterSets,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex, kCMBlockBufferAssureMemoryNowFlag,
    kCMTimeInvalid, kCMVideoCodecType_H264,
};
use objc2_core_video::{
    CVImageBuffer, CVPixelBufferPool, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTDecodeFrameFlags, VTDecodeInfoFlags,
    VTDecompressionOutputCallbackRecord, VTDecompressionSession, VTEncodeInfoFlags,
    VTSessionCopyProperty, VTSessionSetProperty, kVTCompressionPropertyKey_AllowFrameReordering,
    kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_DataRateLimits,
    kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_RealTime,
    kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
    kVTDecompressionPropertyKey_RealTime,
    kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder,
    kVTEncodeFrameOptionKey_ForceKeyFrame, kVTProfileLevel_H264_ConstrainedHigh_AutoLevel,
    kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder,
    kVTVideoEncoderSpecification_EnableLowLatencyRateControl,
    kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
};

use crate::measure::host_ns;

// ---------------------------------------------------------------------------
// Petits utilitaires Core Foundation
// ---------------------------------------------------------------------------

fn cf_bool(value: bool) -> &'static CFType {
    CFBoolean::new(value)
}

fn set_property(session: &CFType, key: &CFString, value: &CFType) -> anyhow::Result<()> {
    // SAFETY: `session` est une session VideoToolbox vivante, `value` un
    // objet CF du type attendu par la clé (booléen, nombre ou tableau).
    let status = unsafe { VTSessionSetProperty(session, key, Some(value)) };
    ensure!(status == 0, "VTSessionSetProperty({key}) : {status}");
    Ok(())
}

/// Lit une propriété booléenne ; `None` si la session ne la rend pas.
fn get_bool_property(session: &CFType, key: &CFString) -> Option<bool> {
    let mut out: *const CFType = std::ptr::null();
    // SAFETY: `out` reçoit un objet CF retenu (+1) ou reste nul.
    let status = unsafe {
        VTSessionCopyProperty(session, key, None, (&mut out as *mut *const CFType).cast())
    };
    let ptr = NonNull::new(out.cast_mut())?;
    // SAFETY: objet rendu retenu par une fonction « Copy ».
    let value = unsafe { CFRetained::from_raw(ptr) };
    if status != 0 {
        return None;
    }
    value.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
}

/// Attributs des tampons NV12 pleine échelle, adossés à des IOSurface et
/// compatibles Metal (ce que `gpui::surface` affiche, comme en T18).
pub fn nv12_attributes(size: Option<(i32, i32)>) -> CFRetained<CFDictionary<CFString, CFType>> {
    let format = CFNumber::new_i32(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange as i32);
    let io_surface: CFRetained<CFDictionary<CFString, CFType>> = CFDictionary::empty();
    // SAFETY: constantes `CFStringRef` exportées par CoreVideo.
    let (k_format, k_io, k_metal) = unsafe {
        (
            kCVPixelBufferPixelFormatTypeKey,
            kCVPixelBufferIOSurfacePropertiesKey,
            kCVPixelBufferMetalCompatibilityKey,
        )
    };
    let mut keys: Vec<&CFString> = vec![k_format, k_io, k_metal];
    let mut values: Vec<&CFType> = vec![&format, &io_surface, cf_bool(true)];
    let dims = size.map(|(w, h)| (CFNumber::new_i32(w), CFNumber::new_i32(h)));
    if let Some((w, h)) = &dims {
        // SAFETY: constantes `CFStringRef` exportées par CoreVideo.
        unsafe {
            keys.push(objc2_core_video::kCVPixelBufferWidthKey);
            keys.push(objc2_core_video::kCVPixelBufferHeightKey);
        }
        values.push(w);
        values.push(h);
    }
    CFDictionary::from_slices(&keys, &values)
}

// ---------------------------------------------------------------------------
// Analyse H.264 (types de NAL et de tranche)
// ---------------------------------------------------------------------------

/// Tranches vues, par type.
#[derive(Clone, Copy, Debug, Default)]
pub struct SliceCounts {
    pub i: u32,
    pub p: u32,
    pub b: u32,
    /// SP / SI (jamais attendues).
    pub other: u32,
    /// En-tête de tranche illisible.
    pub unparsed: u32,
}

impl SliceCounts {
    pub fn add(&mut self, other: &SliceCounts) {
        self.i += other.i;
        self.p += other.p;
        self.b += other.b;
        self.other += other.other;
        self.unparsed += other.unparsed;
    }
}

/// NAL d'un tampon AVCC (longueur sur 4 octets puis contenu).
fn avcc_nals(data: &[u8]) -> Vec<&[u8]> {
    let mut nals = Vec::new();
    let mut rest = data;
    while rest.len() >= 4 {
        let len = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        if len == 0 || rest.len() < 4 + len {
            break;
        }
        nals.push(&rest[4..4 + len]);
        rest = &rest[4 + len..];
    }
    nals
}

/// Lecteur de bits d'un en-tête de tranche, octets d'échappement
/// (`00 00 03`) retirés.
struct Bits {
    bytes: Vec<u8>,
    pos: usize,
}

impl Bits {
    fn new(payload: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(32);
        let mut zeros = 0;
        for &b in payload.iter().take(32) {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            bytes.push(b);
        }
        Self { bytes, pos: 0 }
    }

    fn bit(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(u32::from(bit))
    }

    /// Exp-Golomb non signé.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let mut value = 0u32;
        for _ in 0..zeros {
            value = (value << 1) | self.bit()?;
        }
        Some((1u32 << zeros) - 1 + value)
    }
}

/// Type de NAL et, pour une tranche (1 ou 5), son type (0 à 9).
fn analyse(data: &[u8]) -> (bool, SliceCounts) {
    let mut counts = SliceCounts::default();
    let mut idr = false;
    for nal in avcc_nals(data) {
        let Some(&header) = nal.first() else { continue };
        let kind = header & 0x1f;
        if kind == 5 {
            idr = true;
        }
        if kind != 1 && kind != 5 {
            continue;
        }
        let mut bits = Bits::new(&nal[1..]);
        let slice_type = bits.ue().and_then(|_first_mb| bits.ue());
        match slice_type.map(|t| t % 5) {
            Some(0) => counts.p += 1,
            Some(1) => counts.b += 1,
            Some(2) => counts.i += 1,
            Some(_) => counts.other += 1,
            None => counts.unparsed += 1,
        }
    }
    (idr, counts)
}

// ---------------------------------------------------------------------------
// Encodeur
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct EncoderConfig {
    pub width: i32,
    pub height: i32,
    pub fps: u32,
    pub bitrate_bps: u32,
    /// `kVTVideoEncoderSpecification_EnableLowLatencyRateControl`.
    pub low_latency: bool,
}

/// Image encodée, telle qu'elle partirait sur le réseau.
pub struct EncodedFrame {
    pub id: u64,
    pub pts: CMTime,
    pub keyframe: bool,
    /// SPS, PPS… (non vide sur une image clé).
    pub parameter_sets: Vec<Vec<u8>>,
    /// NAL au format AVCC (longueur sur 4 octets).
    pub data: Vec<u8>,
    pub slices: SliceCounts,
    /// DTS valide et différent du PTS (réordonnancement).
    pub dts_differs: bool,
    pub encoded_ns: u64,
}

pub enum EncodeEvent {
    Frame(EncodedFrame),
    Dropped { id: u64, status: i32 },
}

type EncodeSink = Box<dyn Fn(EncodeEvent) + Send + Sync>;

pub struct Encoder {
    session: CFRetained<VTCompressionSession>,
    ctx: *mut EncodeSink,
    pub hardware: Option<bool>,
    duration: CMTime,
}

// SAFETY: une `VTCompressionSession` est un objet CF à compteur atomique ;
// les exemples n'appellent `encode` que depuis un seul fil (ou une file de
// répartition série) à la fois. Le contexte est `Send + Sync`.
unsafe impl Send for Encoder {}
// SAFETY: voir ci-dessus ; `encode` ne modifie rien côté Rust.
unsafe impl Sync for Encoder {}

/// Rappel de sortie de `VTCompressionSessionCreate`.
///
/// # Safety
///
/// Appelé par VideoToolbox seulement : `out_refcon` est le `Box<EncodeSink>`
/// passé à la création (libéré après `invalidate`), `source_refcon` est
/// l'identifiant passé à `encode_frame`, et `sample` est nul ou valide
/// pendant l'appel.
unsafe extern "C-unwind" fn compression_output(
    out_refcon: *mut c_void,
    source_refcon: *mut c_void,
    status: i32,
    flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    // SAFETY: `out_refcon` est le `Box<EncodeSink>` créé dans
    // `Encoder::new`, libéré seulement après `invalidate` (plus d'appel).
    let sink = unsafe { &*(out_refcon as *const EncodeSink) };
    let id = source_refcon as usize as u64;
    if status != 0 || sample.is_null() || flags.contains(VTEncodeInfoFlags::FrameDropped) {
        sink(EncodeEvent::Dropped { id, status });
        return;
    }
    // SAFETY: tampon non nul, valide pendant l'appel.
    let sample = unsafe { &*sample };
    match encoded_from_sample(id, sample) {
        Ok(frame) => sink(EncodeEvent::Frame(frame)),
        Err(error) => {
            eprintln!("image {id} encodée illisible : {error:#}");
            sink(EncodeEvent::Dropped { id, status: -1 });
        }
    }
}

fn encoded_from_sample(id: u64, sample: &CMSampleBuffer) -> anyhow::Result<EncodedFrame> {
    let encoded_ns = host_ns();
    // SAFETY: lectures sur un `CMSampleBuffer` valide.
    let (block, pts, dts, format) = unsafe {
        (
            sample.data_buffer().context("pas de données")?,
            sample.presentation_time_stamp(),
            sample.decode_time_stamp(),
            sample.format_description(),
        )
    };
    // SAFETY: lecture de la longueur d'un `CMBlockBuffer` valide.
    let len = unsafe { block.data_length() };
    let mut data = vec![0u8; len];
    if len > 0 {
        // SAFETY: `data` fait exactement `len` octets.
        let status = unsafe {
            block.copy_data_bytes(0, len, NonNull::new_unchecked(data.as_mut_ptr().cast()))
        };
        ensure!(status == 0, "CMBlockBufferCopyDataBytes : {status}");
    }
    let (keyframe, slices) = analyse(&data);
    let mut parameter_sets = Vec::new();
    if keyframe && let Some(format) = format {
        parameter_sets = h264_parameter_sets(&format)?;
    }
    let dts_differs =
        (dts.flags.0 & 1) != 0 && (dts.value != pts.value || dts.timescale != pts.timescale);
    Ok(EncodedFrame {
        id,
        pts,
        keyframe,
        parameter_sets,
        data,
        slices,
        dts_differs,
        encoded_ns,
    })
}

fn h264_parameter_sets(format: &CMFormatDescription) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut count = 0usize;
    let mut header_len = 0i32;
    // SAFETY: pointeurs de sortie valides ou nuls, description H.264.
    let status = unsafe {
        CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            format,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut count,
            &mut header_len,
        )
    };
    ensure!(status == 0, "GetH264ParameterSetAtIndex : {status}");
    ensure!(
        header_len == 4,
        "longueur d'en-tête NAL inattendue : {header_len}"
    );
    let mut sets = Vec::with_capacity(count);
    for index in 0..count {
        let mut ptr: *const u8 = std::ptr::null();
        let mut size = 0usize;
        // SAFETY: `ptr` pointe dans `format`, retenu pendant la copie.
        let status = unsafe {
            CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                format,
                index,
                &mut ptr,
                &mut size,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        ensure!(
            status == 0 && !ptr.is_null(),
            "jeu de paramètres {index} : {status}"
        );
        // SAFETY: `size` octets lisibles à `ptr` tant que `format` vit.
        sets.push(unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec());
    }
    Ok(sets)
}

impl Encoder {
    pub fn new(config: EncoderConfig, sink: EncodeSink) -> anyhow::Result<Self> {
        // SAFETY: constantes `CFStringRef` exportées par VideoToolbox.
        let mut spec_keys: Vec<&CFString> =
            vec![unsafe { kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder }];
        let mut spec_values: Vec<&CFType> = vec![cf_bool(true)];
        if config.low_latency {
            // SAFETY: idem.
            spec_keys.push(unsafe { kVTVideoEncoderSpecification_EnableLowLatencyRateControl });
            spec_values.push(cf_bool(true));
        }
        let spec: CFRetained<CFDictionary<CFString, CFType>> =
            CFDictionary::from_slices(&spec_keys, &spec_values);
        let source_attributes = nv12_attributes(Some((config.width, config.height)));
        let ctx: *mut EncodeSink = Box::into_raw(Box::new(sink));
        let mut out: *mut VTCompressionSession = std::ptr::null_mut();
        // SAFETY: dictionnaires CF valides ; `ctx` vit jusqu'au `Drop` de
        // l'encodeur, après `invalidate` ; `out` reçoit une session (+1).
        let status = unsafe {
            VTCompressionSession::create(
                None,
                config.width,
                config.height,
                kCMVideoCodecType_H264,
                Some(spec.as_ref()),
                Some(source_attributes.as_ref()),
                None,
                Some(compression_output),
                ctx.cast(),
                NonNull::from(&mut out),
            )
        };
        let Some(ptr) = NonNull::new(out).filter(|_| status == 0) else {
            // SAFETY: aucune session n'a été créée, le contexte est à nous.
            drop(unsafe { Box::from_raw(ctx) });
            bail!("VTCompressionSessionCreate : {status}");
        };
        // SAFETY: session rendue retenue par une fonction « Create ».
        let session = unsafe { CFRetained::from_raw(ptr) };
        let mut encoder = Self {
            session,
            ctx,
            hardware: None,
            duration: CMTime_make(1, config.fps as i32),
        };
        encoder.configure(&config)?;
        Ok(encoder)
    }

    fn configure(&mut self, config: &EncoderConfig) -> anyhow::Result<()> {
        let s: &CFType = &self.session;
        let fps = CFNumber::new_i32(config.fps as i32);
        let bitrate = CFNumber::new_i32(config.bitrate_bps as i32);
        // Plafond : 1,5 × le débit moyen, sur 1 s (en octets).
        let limit_bytes = CFNumber::new_i64(i64::from(config.bitrate_bps) * 3 / 2 / 8);
        let one_second = CFNumber::new_f64(1.0);
        let limits = objc2_core_foundation::CFArray::<CFType>::from_objects(&[
            &*limit_bytes as &CFType,
            &*one_second as &CFType,
        ]);
        let keyframe_interval = CFNumber::new_f64(10.0);
        // SAFETY: constantes `CFStringRef` exportées par VideoToolbox.
        unsafe {
            set_property(s, kVTCompressionPropertyKey_RealTime, cf_bool(true))?;
            set_property(
                s,
                kVTCompressionPropertyKey_AllowFrameReordering,
                cf_bool(false),
            )?;
            set_property(
                s,
                kVTCompressionPropertyKey_ProfileLevel,
                kVTProfileLevel_H264_ConstrainedHigh_AutoLevel,
            )?;
            set_property(s, kVTCompressionPropertyKey_ExpectedFrameRate, &fps)?;
            set_property(s, kVTCompressionPropertyKey_AverageBitRate, &bitrate)?;
            set_property(s, kVTCompressionPropertyKey_DataRateLimits, &limits)?;
            set_property(
                s,
                kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
                &keyframe_interval,
            )?;
            let status = self.session.prepare_to_encode_frames();
            ensure!(status == 0, "PrepareToEncodeFrames : {status}");
            self.hardware = get_bool_property(
                s,
                kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
            );
        }
        Ok(())
    }

    /// Pool de tampons source de l'encodeur (évite une copie).
    pub fn pixel_buffer_pool(&self) -> Option<CFRetained<CVPixelBufferPool>> {
        // SAFETY: session valide.
        unsafe { self.session.pixel_buffer_pool() }
    }

    pub fn encode(
        &self,
        image: &CVImageBuffer,
        pts: CMTime,
        id: u64,
        force_keyframe: bool,
    ) -> anyhow::Result<()> {
        let options: Option<CFRetained<CFDictionary<CFString, CFType>>> =
            force_keyframe.then(|| {
                // SAFETY: constante `CFStringRef` exportée par VideoToolbox.
                let key = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
                CFDictionary::from_slices(&[key], &[cf_bool(true)])
            });
        let mut flags = VTEncodeInfoFlags::empty();
        // SAFETY: image et options valides ; l'identifiant passe comme
        // pointeur opaque et revient tel quel dans le rappel.
        let status = unsafe {
            self.session.encode_frame(
                image,
                pts,
                self.duration,
                options.as_deref().map(AsRef::as_ref),
                id as usize as *mut c_void,
                &mut flags,
            )
        };
        ensure!(status == 0, "VTCompressionSessionEncodeFrame : {status}");
        Ok(())
    }

    /// Rend toutes les images en attente.
    pub fn flush(&self) {
        // SAFETY: session valide ; `kCMTimeInvalid` = toutes les images.
        unsafe {
            let _ = self.session.complete_frames(kCMTimeInvalid);
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: après `invalidate`, plus aucun rappel n'utilise `ctx`.
        unsafe {
            self.session.invalidate();
            drop(Box::from_raw(self.ctx));
        }
    }
}

#[allow(non_snake_case)]
pub fn CMTime_make(value: i64, timescale: i32) -> CMTime {
    // SAFETY: fonction pure de CoreMedia.
    unsafe { CMTime::new(value, timescale) }
}

// ---------------------------------------------------------------------------
// Décodeur
// ---------------------------------------------------------------------------

/// Image décodée (tampon IOSurface NV12), envoyable entre fils.
pub struct SendImage(pub CFRetained<CVImageBuffer>);

// SAFETY: objet CF à compteur atomique, plus écrit après le décodage.
unsafe impl Send for SendImage {}

pub struct DecodeEvent {
    pub id: u64,
    pub status: i32,
    pub image: Option<SendImage>,
    pub decoded_ns: u64,
}

type DecodeSink = Box<dyn Fn(DecodeEvent) + Send + Sync>;

pub struct Decoder {
    session: Option<CFRetained<VTDecompressionSession>>,
    format: Option<CFRetained<CMFormatDescription>>,
    ctx: *mut DecodeSink,
    pub hardware: Option<bool>,
    pub sessions_created: u32,
}

// SAFETY: utilisé par un seul fil à la fois ; objets CF à compteur atomique.
unsafe impl Send for Decoder {}

/// Rappel de sortie de `VTDecompressionSessionCreate`.
///
/// # Safety
///
/// Appelé par VideoToolbox seulement : `out_refcon` est le `Box<DecodeSink>`
/// du décodeur (libéré après `invalidate`), `source_refcon` est
/// l'identifiant passé à `decode_frame`, et `image` est nul ou prêté (+0)
/// pendant l'appel.
unsafe extern "C-unwind" fn decompression_output(
    out_refcon: *mut c_void,
    source_refcon: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _pts: CMTime,
    _duration: CMTime,
) {
    let decoded_ns = host_ns();
    // SAFETY: `out_refcon` est le `Box<DecodeSink>` du décodeur, libéré
    // seulement après `invalidate`.
    let sink = unsafe { &*(out_refcon as *const DecodeSink) };
    let id = source_refcon as usize as u64;
    let image = if status == 0 && !flags.contains(VTDecodeInfoFlags::FrameDropped) {
        // SAFETY: image prêtée (+0) pendant l'appel : on la retient.
        NonNull::new(image).map(|p| SendImage(unsafe { CFRetained::retain(p) }))
    } else {
        None
    };
    sink(DecodeEvent {
        id,
        status,
        image,
        decoded_ns,
    });
}

impl Decoder {
    pub fn new(sink: DecodeSink) -> Self {
        Self {
            session: None,
            format: None,
            ctx: Box::into_raw(Box::new(sink)),
            hardware: None,
            sessions_created: 0,
        }
    }

    fn open(&mut self, parameter_sets: &[Vec<u8>]) -> anyhow::Result<()> {
        ensure!(parameter_sets.len() >= 2, "SPS et PPS attendus");
        let pointers: Vec<NonNull<u8>> = parameter_sets
            .iter()
            .map(|s| NonNull::new(s.as_ptr().cast_mut()).context("jeu de paramètres vide"))
            .collect::<anyhow::Result<_>>()?;
        let sizes: Vec<usize> = parameter_sets.iter().map(Vec::len).collect();
        let mut format: *const CMFormatDescription = std::ptr::null();
        // SAFETY: tableaux de `len` pointeurs et tailles valides ; `format`
        // reçoit une description retenue (+1).
        let status = unsafe {
            CMVideoFormatDescriptionCreateFromH264ParameterSets(
                None,
                parameter_sets.len(),
                NonNull::new_unchecked(pointers.as_ptr().cast_mut()),
                NonNull::new_unchecked(sizes.as_ptr().cast_mut()),
                4,
                NonNull::from(&mut format),
            )
        };
        let ptr = NonNull::new(format.cast_mut())
            .filter(|_| status == 0)
            .with_context(|| format!("CreateFromH264ParameterSets : {status}"))?;
        // SAFETY: description rendue retenue par une fonction « Create ».
        let format = unsafe { CFRetained::from_raw(ptr) };

        if let Some(session) = &self.session {
            // SAFETY: session et description valides.
            if unsafe { session.can_accept_format_description(&format) } {
                self.format = Some(format);
                return Ok(());
            }
            // SAFETY: session valide, vidée puis remplacée juste après (les
            // images en cours arrivent encore par le rappel).
            unsafe {
                let _ = session.wait_for_asynchronous_frames();
                session.invalidate();
            }
            self.session = None;
        }

        // SAFETY: constante `CFStringRef` exportée par VideoToolbox.
        let spec: CFRetained<CFDictionary<CFString, CFType>> = CFDictionary::from_slices(
            &[unsafe { kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder }],
            &[cf_bool(true)],
        );
        let destination = nv12_attributes(None);
        let record = VTDecompressionOutputCallbackRecord {
            decompressionOutputCallback: Some(decompression_output),
            decompressionOutputRefCon: self.ctx.cast(),
        };
        let mut out: *mut VTDecompressionSession = std::ptr::null_mut();
        // SAFETY: arguments valides ; `ctx` vit jusqu'au `Drop`, après
        // `invalidate` ; `out` reçoit une session retenue (+1).
        let status = unsafe {
            VTDecompressionSession::create(
                None,
                &format,
                Some(spec.as_ref()),
                Some(destination.as_ref()),
                &record,
                NonNull::from(&mut out),
            )
        };
        let ptr = NonNull::new(out)
            .filter(|_| status == 0)
            .with_context(|| format!("VTDecompressionSessionCreate : {status}"))?;
        // SAFETY: session rendue retenue par une fonction « Create ».
        let session = unsafe { CFRetained::from_raw(ptr) };
        let s: &CFType = &session;
        // SAFETY: constantes `CFStringRef` exportées par VideoToolbox.
        unsafe {
            set_property(s, kVTDecompressionPropertyKey_RealTime, cf_bool(true))?;
            self.hardware = get_bool_property(
                s,
                kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder,
            );
        }
        self.sessions_created += 1;
        self.session = Some(session);
        self.format = Some(format);
        Ok(())
    }

    /// Décode une image reçue en octets. Le résultat arrive par le rappel.
    pub fn decode(&mut self, frame: &EncodedFrame) -> anyhow::Result<()> {
        if !frame.parameter_sets.is_empty() {
            self.open(&frame.parameter_sets)?;
        }
        let (Some(session), Some(format)) = (&self.session, &self.format) else {
            bail!("image {} reçue avant la première image clé", frame.id);
        };
        let len = frame.data.len();
        ensure!(len > 0, "image {} vide", frame.id);
        let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
        // SAFETY: le bloc est alloué par CoreMedia (`AssureMemoryNow`),
        // puis rempli par copie de `frame.data`.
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
        let block = NonNull::new(block)
            .filter(|_| status == 0)
            .with_context(|| format!("CMBlockBufferCreateWithMemoryBlock : {status}"))?;
        // SAFETY: bloc rendu retenu par une fonction « Create ».
        let block = unsafe { CFRetained::from_raw(block) };
        // SAFETY: `frame.data` fait `len` octets, le bloc aussi.
        let status = unsafe {
            CMBlockBuffer::replace_data_bytes(
                NonNull::new_unchecked(frame.data.as_ptr().cast_mut().cast()),
                &block,
                0,
                len,
            )
        };
        ensure!(status == 0, "CMBlockBufferReplaceDataBytes : {status}");
        let timing = CMSampleTimingInfo {
            duration: kCMTimeInvalid_value(),
            presentationTimeStamp: frame.pts,
            decodeTimeStamp: kCMTimeInvalid_value(),
        };
        let mut sample: *mut CMSampleBuffer = std::ptr::null_mut();
        // SAFETY: un échantillon, une entrée de temps, une taille.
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
            .with_context(|| format!("CMSampleBufferCreateReady : {status}"))?;
        // SAFETY: échantillon rendu retenu par une fonction « Create ».
        let sample = unsafe { CFRetained::from_raw(sample) };
        let mut info = VTDecodeInfoFlags::empty();
        // SAFETY: session et échantillon valides ; l'identifiant revient
        // tel quel dans le rappel.
        let status = unsafe {
            session.decode_frame(
                &sample,
                VTDecodeFrameFlags::Frame_EnableAsynchronousDecompression,
                frame.id as usize as *mut c_void,
                &mut info,
            )
        };
        ensure!(status == 0, "VTDecompressionSessionDecodeFrame : {status}");
        Ok(())
    }

    /// Attend la fin des décodages en cours.
    pub fn flush(&self) {
        if let Some(session) = &self.session {
            // SAFETY: session valide.
            unsafe {
                let _ = session.wait_for_asynchronous_frames();
            }
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: après `invalidate`, plus aucun rappel n'utilise `ctx`.
        unsafe {
            if let Some(session) = self.session.take() {
                let _ = session.wait_for_asynchronous_frames();
                session.invalidate();
            }
            drop(Box::from_raw(self.ctx));
        }
    }
}

#[allow(non_snake_case)]
fn kCMTimeInvalid_value() -> CMTime {
    // SAFETY: lecture d'une constante de CoreMedia.
    unsafe { kCMTimeInvalid }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_types_from_headers() {
        // Tranche IDR (type 5) : first_mb = 0 (« 1 »), slice_type = 7 (I,
        // « 0001000 ») → octet 0b1000_1000.
        let idr = [0, 0, 0, 2, 0x65, 0b1000_1000];
        let (key, counts) = analyse(&idr);
        assert!(key);
        assert_eq!(counts.i, 1);
        // Tranche non IDR, slice_type = 5 (P, « 00110 ») → 0b1001_1000.
        let p = [0, 0, 0, 2, 0x41, 0b1001_1000];
        assert_eq!(analyse(&p).1.p, 1);
        // slice_type = 6 (B, « 00111 ») → 0b1001_1100.
        let b = [0, 0, 0, 2, 0x41, 0b1001_1100];
        assert_eq!(analyse(&b).1.b, 1);
    }
}
