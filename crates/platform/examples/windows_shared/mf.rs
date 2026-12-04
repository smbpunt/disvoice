//! Media Foundation pour les exemples T21 (jetable) : encodeur H.264 sans
//! images B (matériel d'abord, logiciel sinon, en disant lequel), et outils
//! communs aux MFT (types, échantillons, sorties). Le décodeur est dans
//! `mf_decoder.rs`.
//!
//! L'encodeur vit dans son propre fil (MTA). Un MFT matériel est
//! asynchrone : il réclame les images (`METransformNeedInput`) et annonce
//! ses sorties (`METransformHaveOutput`) par des événements, lus par un
//! second fil et renvoyés dans le même canal que les images, pour ne jamais
//! retarder une sortie en attendant une entrée. Le MFT logiciel (« H264
//! Encoder MFT » de Microsoft) est synchrone.
//!
//! Sur le réseau ne partiraient que les octets rendus (Annex B) : le
//! décodeur ne reçoit rien d'autre.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
    CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, ICodecAPI, IMF2DBuffer,
    IMFActivate, IMFDXGIDeviceManager, IMFMediaEventGenerator, IMFMediaType, IMFSample,
    IMFShutdown, IMFTransform, MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS, METransformDrainComplete,
    METransformHaveOutput, METransformNeedInput, MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE, MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_SA_D3D11_AWARE, MF_TRANSFORM_ASYNC,
    MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION, MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFSTARTUP_FULL,
    MFSampleExtension_CleanPoint, MFShutdown, MFStartup, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT,
    MFT_ENUM_HARDWARE_VENDOR_ID_Attribute, MFT_FRIENDLY_NAME_Attribute, MFT_MESSAGE_COMMAND_DRAIN,
    MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_END_OF_STREAM,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_Base,
    eAVEncH264VProfile_High, eAVEncH264VProfile_Main,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};
use windows::core::{GUID, Interface as _, PWSTR};

use crate::d3d::Gpu;
use crate::h264::{self, SliceCounts};
use crate::measure::{ComGuard, SendCom, host_ns};

// ---------------------------------------------------------------------------
// Démarrage de Media Foundation
// ---------------------------------------------------------------------------

/// `MFStartup` / `MFShutdown` (comptés par le système).
pub struct MfGuard;

impl MfGuard {
    pub fn start() -> anyhow::Result<Self> {
        // SAFETY: démarrage de Media Foundation, équilibré par `Drop`.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.context("MFStartup")?;
        Ok(Self)
    }
}

impl Drop for MfGuard {
    fn drop(&mut self) {
        // SAFETY: équilibre le `MFStartup` réussi.
        let _ = unsafe { MFShutdown() };
    }
}

// ---------------------------------------------------------------------------
// Petits outils communs aux MFT
// ---------------------------------------------------------------------------

pub fn pack(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

/// Durée d'une image en unités de 100 ns.
pub fn frame_duration(fps: u32) -> i64 {
    10_000_000 / i64::from(fps.max(1))
}

/// Numéro d'image retrouvé depuis l'horodatage (`id × durée`).
pub fn id_from_time(time: i64, fps: u32) -> u64 {
    let d = frame_duration(fps);
    ((time.max(0) + d / 2) / d) as u64
}

pub fn video_type(
    subtype: &GUID,
    width: u32,
    height: u32,
    fps: u32,
) -> anyhow::Result<IMFMediaType> {
    // SAFETY: type de média neuf, attributs de types attendus.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(t)
    }
}

/// Échantillon en mémoire contenant `data`.
pub fn memory_sample(data: &[u8], time: i64, duration: i64) -> anyhow::Result<IMFSample> {
    // SAFETY: tampon de `data.len()` octets verrouillé pendant la copie.
    unsafe {
        let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut ptr = std::ptr::null_mut();
        buffer.Lock(&mut ptr, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(data.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(time)?;
        sample.SetSampleDuration(duration)?;
        Ok(sample)
    }
}

/// Échantillon qui enveloppe une texture NV12 du GPU (sans copie).
pub fn texture_sample(
    texture: &ID3D11Texture2D,
    time: i64,
    duration: i64,
) -> anyhow::Result<IMFSample> {
    // SAFETY: texture vivante du périphérique confié au MFT ; le tampon
    // DXGI la retient tant que l'échantillon vit.
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)
            .context("MFCreateDXGISurfaceBuffer")?;
        let len = buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?;
        buffer.SetCurrentLength(len)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(time)?;
        sample.SetSampleDuration(duration)?;
        Ok(sample)
    }
}

/// Gestionnaire DXGI qui confie le périphérique D3D11 à un MFT.
pub fn device_manager(gpu: &Gpu) -> anyhow::Result<IMFDXGIDeviceManager> {
    let mut token = 0u32;
    let mut manager = None;
    // SAFETY: création du gestionnaire puis association au périphérique.
    unsafe {
        MFCreateDXGIDeviceManager(&mut token, &mut manager).context("MFCreateDXGIDeviceManager")?;
        let manager = manager.context("gestionnaire DXGI absent")?;
        manager
            .ResetDevice(&gpu.device, token)
            .context("IMFDXGIDeviceManager::ResetDevice")?;
        Ok(manager)
    }
}

/// Résultat d'un `ProcessOutput`.
pub enum Output {
    Sample(IMFSample),
    NeedMoreInput,
    StreamChange,
}

/// Un appel à `ProcessOutput` sur le flux 0.
pub fn process_output(mft: &IMFTransform) -> anyhow::Result<Output> {
    // SAFETY: structure de sortie possédée ici ; les deux champs
    // `ManuallyDrop` sont repris (et donc libérés) après l'appel, que le
    // MFT ait fourni l'échantillon ou rempli le nôtre.
    unsafe {
        let info = mft.GetOutputStreamInfo(0)?;
        let provides = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                as u32
            != 0;
        let ours = if provides {
            None
        } else {
            let buffer = MFCreateMemoryBuffer(info.cbSize.max(1))?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            Some(sample)
        };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(ours),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        let result = mft.ProcessOutput(0, &mut buffers, &mut status);
        let sample = ManuallyDrop::take(&mut buffers[0].pSample);
        drop(ManuallyDrop::take(&mut buffers[0].pEvents));
        match result {
            Ok(()) => sample
                .map(Output::Sample)
                .context("ProcessOutput a réussi sans échantillon"),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Output::NeedMoreInput),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::StreamChange),
            Err(e) => Err(e).context("ProcessOutput"),
        }
    }
}

/// Octets d'un échantillon (tampons mis bout à bout), horodatage et
/// drapeau « point de reprise » (image clé).
pub fn sample_bytes(sample: &IMFSample) -> anyhow::Result<(Vec<u8>, i64, bool)> {
    // SAFETY: tampon contigu verrouillé pendant la copie de `len` octets.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        buffer.Lock(&mut ptr, None, Some(&mut len))?;
        let data = std::slice::from_raw_parts(ptr, len as usize).to_vec();
        buffer.Unlock()?;
        let time = sample.GetSampleTime().unwrap_or(-1);
        let clean = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        Ok((data, time, clean))
    }
}

fn variant_u32(value: u32) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: écriture du type et de la valeur d'un VARIANT neuf (aucune
    // ressource à libérer pour VT_UI4).
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_UI4;
        inner.Anonymous.ulVal = value;
    }
    v
}

pub fn variant_bool(value: bool) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: idem, VT_BOOL (VARIANT_TRUE = -1).
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal =
            windows::Win32::Foundation::VARIANT_BOOL(if value { -1 } else { 0 });
    }
    v
}

/// Règle une propriété `ICodecAPI` et rend « nom=valeur : ok/refusé ».
fn codec_set(codec: &ICodecAPI, key: &GUID, name: &str, value: VARIANT, shown: &str) -> String {
    // SAFETY: clé et VARIANT valides pendant l'appel.
    match unsafe { codec.SetValue(key, &value) } {
        Ok(()) => format!("{name}={shown} : ok"),
        Err(e) => format!("{name}={shown} : refusé ({:#010x})", e.code().0),
    }
}

// ---------------------------------------------------------------------------
// Encodeur
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum EncoderChoice {
    /// Matériel d'abord, logiciel sinon.
    Auto,
    Hardware,
    Software,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Profile {
    Baseline,
    Main,
    High,
}

#[derive(Clone, Copy, Debug)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_bps: u32,
    pub profile: Profile,
    /// Images entre deux images clés.
    pub gop: u32,
}

/// Ce qui a été pris, et pourquoi pas les autres.
#[derive(Clone, Debug, Default)]
pub struct EncoderInfo {
    pub name: String,
    pub hardware: bool,
    pub async_mft: bool,
    /// Entrée en textures du GPU (gestionnaire D3D accepté).
    pub d3d: bool,
    pub vendor: String,
    /// Résultat de chaque réglage `ICodecAPI`.
    pub settings: Vec<String>,
    /// Encodeurs essayés avant celui-ci, avec la raison de l'échec.
    pub rejected: Vec<String>,
    /// Tous les encodeurs H.264 trouvés (nom, matériel).
    pub found: Vec<(String, bool)>,
}

pub enum FrameData {
    /// Texture NV12 du périphérique partagé.
    Gpu(SendCom<ID3D11Texture2D>),
    /// NV12 en mémoire, plans contigus, pas = largeur.
    Cpu(Vec<u8>),
}

pub struct InputFrame {
    pub id: u64,
    pub data: FrameData,
    /// Retient l'emplacement de l'anneau de textures tant que l'encodeur
    /// peut encore lire l'image.
    pub hold: Option<Arc<()>>,
}

/// Image encodée, telle qu'elle partirait sur le réseau.
pub struct EncodedFrame {
    pub id: u64,
    /// NAL au format Annex B.
    pub data: Vec<u8>,
    pub keyframe: bool,
    pub idr: bool,
    pub sps: bool,
    pub slices: SliceCounts,
    pub encoded_ns: u64,
    pub time: i64,
}

pub enum EncoderEvent {
    Frame(EncodedFrame),
    /// Image jamais rendue : file d'attente pleine, ou sautée par le MFT.
    Dropped {
        id: u64,
        by_mft: bool,
    },
    Error(String),
}

/// Compteurs internes à l'encodeur, rendus à la fin.
#[derive(Clone, Debug, Default)]
pub struct EncoderStats {
    pub input_errors: u64,
    pub not_accepting: u64,
    pub stream_changes: u64,
    pub output_errors: u64,
    pub drain_complete: bool,
    pub max_queue: usize,
    pub need_input_events: u64,
    pub have_output_events: u64,
}

enum Msg {
    Frame(InputFrame),
    Event(u32),
    EventsEnded(String),
    Stop,
}

/// File d'attente maximale avant de jeter les images les plus anciennes.
const MAX_QUEUE: usize = 3;

pub struct EncoderHandle {
    tx: Sender<Msg>,
    done: Receiver<EncoderStats>,
    pub info: EncoderInfo,
}

impl EncoderHandle {
    /// Crée l'encodeur dans son fil ; rend une erreur si aucun encodeur
    /// n'accepte la configuration.
    pub fn spawn(
        gpu: Option<Gpu>,
        config: EncoderConfig,
        choice: EncoderChoice,
        sink: Box<dyn FnMut(EncoderEvent) + Send>,
    ) -> anyhow::Result<Self> {
        let (tx, rx) = mpsc::channel::<Msg>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<anyhow::Result<EncoderInfo>>(1);
        let (done_tx, done_rx) = mpsc::sync_channel::<EncoderStats>(1);
        let events_tx = tx.clone();
        // SAFETY: le périphérique D3D11 est libre de fil.
        let gpu = unsafe { SendCom::new(gpu) };
        std::thread::Builder::new()
            .name("encodeur".into())
            .spawn(move || {
                let gpu = gpu;
                encoder_thread(
                    gpu.into_inner(),
                    config,
                    choice,
                    sink,
                    rx,
                    events_tx,
                    ready_tx,
                    done_tx,
                );
            })?;
        let info = ready_rx
            .recv()
            .map_err(|_| anyhow::anyhow!("le fil de l'encodeur s'est arrêté au démarrage"))??;
        Ok(Self {
            tx,
            done: done_rx,
            info,
        })
    }

    pub fn submit(&self, frame: InputFrame) -> bool {
        self.tx.send(Msg::Frame(frame)).is_ok()
    }

    /// Vide l'encodeur et attend la fin (au plus `timeout`).
    pub fn finish(self, timeout: Duration) -> Option<EncoderStats> {
        let _ = self.tx.send(Msg::Stop);
        self.done.recv_timeout(timeout).ok()
    }
}

struct Mft {
    transform: IMFTransform,
    codec: Option<ICodecAPI>,
    /// Gardé vivant tant que le MFT l'utilise.
    _manager: Option<IMFDXGIDeviceManager>,
    /// Objet d'activation, à fermer (`ShutdownObject`) à la fin.
    activate: Option<IMFActivate>,
}

/// Encodeurs H.264 du système : (activation, nom, fabricant, matériel).
fn enumerate(flags: MFT_ENUM_FLAG, hardware: bool) -> Vec<(IMFActivate, String, String, bool)> {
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
    let mut out = Vec::new();
    // SAFETY: le tableau rendu (alloué par COM) contient `count` pointeurs
    // retenus ; chacun est repris (`take`) puis le tableau est libéré.
    unsafe {
        if MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )
        .is_err()
            || list.is_null()
        {
            return out;
        }
        for i in 0..count as usize {
            if let Some(activate) = (*list.add(i)).take() {
                let name = allocated_string(&activate, &MFT_FRIENDLY_NAME_Attribute)
                    .unwrap_or_else(|| "encodeur sans nom".into());
                let vendor = allocated_string(&activate, &MFT_ENUM_HARDWARE_VENDOR_ID_Attribute)
                    .unwrap_or_default();
                out.push((activate, name, vendor, hardware));
            }
        }
        CoTaskMemFree(Some(list as *const _));
    }
    out
}

fn allocated_string(activate: &IMFActivate, key: &GUID) -> Option<String> {
    let mut value = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: chaîne allouée par COM, copiée puis libérée.
    unsafe {
        activate
            .GetAllocatedString(key, &mut value, &mut len)
            .ok()?;
        let s = value.to_string().ok();
        CoTaskMemFree(Some(value.0 as *const _));
        s
    }
}

fn configure(
    activate: &IMFActivate,
    gpu: Option<&Gpu>,
    config: &EncoderConfig,
    info: &mut EncoderInfo,
) -> anyhow::Result<Mft> {
    // SAFETY: appels COM sur un MFT neuf, dans le fil MTA de l'encodeur.
    unsafe {
        let transform: IMFTransform = activate.ActivateObject().context("ActivateObject")?;
        let attrs = transform.GetAttributes().ok();
        let is_async = attrs
            .as_ref()
            .and_then(|a| a.GetUINT32(&MF_TRANSFORM_ASYNC).ok())
            .unwrap_or(0)
            != 0;
        if let Some(a) = &attrs {
            if is_async {
                a.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
                    .context("MF_TRANSFORM_ASYNC_UNLOCK")?;
            }
            let _ = a.SetUINT32(&MF_LOW_LATENCY, 1);
        }
        let mut manager = None;
        let d3d_aware = attrs
            .as_ref()
            .and_then(|a| a.GetUINT32(&MF_SA_D3D11_AWARE).ok())
            .unwrap_or(0)
            != 0;
        if let Some(gpu) = gpu
            && d3d_aware
        {
            let m = device_manager(gpu)?;
            match transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, m.as_raw() as usize) {
                Ok(()) => manager = Some(m),
                Err(e) => info.settings.push(format!(
                    "gestionnaire D3D11 refusé ({:#010x}) : entrée en mémoire",
                    e.code().0
                )),
            }
        }
        info.async_mft = is_async;
        info.d3d = manager.is_some();
        let codec: Option<ICodecAPI> = transform.cast().ok();
        if let Some(c) = &codec {
            let s = &mut info.settings;
            s.push(codec_set(
                c,
                &CODECAPI_AVEncCommonRateControlMode,
                "RateControlMode",
                variant_u32(eAVEncCommonRateControlMode_CBR.0 as u32),
                "CBR",
            ));
            s.push(codec_set(
                c,
                &CODECAPI_AVEncCommonMeanBitRate,
                "MeanBitRate",
                variant_u32(config.bitrate_bps),
                &config.bitrate_bps.to_string(),
            ));
            s.push(codec_set(
                c,
                &CODECAPI_AVLowLatencyMode,
                "LowLatencyMode",
                variant_bool(true),
                "1",
            ));
            s.push(codec_set(
                c,
                &CODECAPI_AVEncMPVDefaultBPictureCount,
                "DefaultBPictureCount",
                variant_u32(0),
                "0",
            ));
            s.push(codec_set(
                c,
                &CODECAPI_AVEncMPVGOPSize,
                "GOPSize",
                variant_u32(config.gop),
                &config.gop.to_string(),
            ));
        } else {
            info.settings
                .push("ICodecAPI absent : aucun réglage fin".into());
        }
        let profile = match config.profile {
            Profile::Baseline => eAVEncH264VProfile_Base.0,
            Profile::Main => eAVEncH264VProfile_Main.0,
            Profile::High => eAVEncH264VProfile_High.0,
        };
        let out = video_type(&MFVideoFormat_H264, config.width, config.height, config.fps)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, config.bitrate_bps)?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, profile as u32)?;
        transform
            .SetOutputType(0, &out, 0)
            .context("SetOutputType (H.264)")?;
        let input = video_type(&MFVideoFormat_NV12, config.width, config.height, config.fps)?;
        transform
            .SetInputType(0, &input, 0)
            .context("SetInputType (NV12)")?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        Ok(Mft {
            transform,
            codec,
            _manager: manager,
            activate: None,
        })
    }
}

fn create(
    gpu: Option<&Gpu>,
    config: &EncoderConfig,
    choice: EncoderChoice,
) -> anyhow::Result<(Mft, EncoderInfo)> {
    let mut hardware = enumerate(MFT_ENUM_FLAG_HARDWARE, true);
    // L'encodeur du fabricant de notre carte d'abord (portable à deux GPU).
    if let Some(gpu) = gpu {
        let ven = format!("VEN_{:04X}", gpu.vendor_id);
        hardware.sort_by_key(|(_, _, vendor, _)| !vendor.eq_ignore_ascii_case(&ven));
    }
    let software = enumerate(MFT_ENUM_FLAG_SYNCMFT, false);
    let mut info = EncoderInfo {
        found: hardware
            .iter()
            .chain(software.iter())
            .map(|(_, n, _, hw)| (n.clone(), *hw))
            .collect(),
        ..Default::default()
    };
    let candidates: Vec<_> = match choice {
        EncoderChoice::Auto => hardware.into_iter().chain(software).collect(),
        EncoderChoice::Hardware => hardware,
        EncoderChoice::Software => software,
    };
    for (activate, name, vendor, hw) in candidates {
        let mut attempt = EncoderInfo::default();
        match configure(&activate, gpu, config, &mut attempt) {
            Ok(mut mft) => {
                mft.activate = Some(activate);
                info.name = name;
                info.vendor = vendor;
                info.hardware = hw;
                info.async_mft = attempt.async_mft;
                info.d3d = attempt.d3d;
                info.settings = attempt.settings;
                return Ok((mft, info));
            }
            Err(e) => {
                info.rejected.push(format!("{name} : {e:#}"));
                // SAFETY: libère l'objet activé (sans effet s'il ne l'a pas été).
                let _ = unsafe { activate.ShutdownObject() };
            }
        }
    }
    bail!(
        "aucun encodeur H.264 utilisable ({:?}) ; trouvés : {:?} ; refus : {:?}",
        choice,
        info.found,
        info.rejected
    )
}

#[allow(clippy::too_many_arguments)]
fn encoder_thread(
    gpu: Option<Gpu>,
    config: EncoderConfig,
    choice: EncoderChoice,
    mut sink: Box<dyn FnMut(EncoderEvent) + Send>,
    rx: Receiver<Msg>,
    events_tx: Sender<Msg>,
    ready: SyncSender<anyhow::Result<EncoderInfo>>,
    done: SyncSender<EncoderStats>,
) {
    let _com = ComGuard::mta();
    let _mf = match MfGuard::start() {
        Ok(g) => g,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let (mft, info) = match create(gpu.as_ref(), &config, choice) {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let is_async = info.async_mft;
    if is_async {
        // SAFETY: un MFT asynchrone est libre de fil ; ses
        // événements sont lus depuis un autre fil MTA (modèle prévu par
        // Media Foundation).
        let generator = mft
            .transform
            .cast::<IMFMediaEventGenerator>()
            .map(|g| unsafe { SendCom::new(g) });
        match generator {
            Ok(generator) => {
                let spawned = std::thread::Builder::new()
                    .name("événements MFT".into())
                    .spawn(move || event_thread(generator, events_tx));
                if let Err(e) = spawned {
                    let _ = ready.send(Err(e.into()));
                    return;
                }
            }
            Err(e) => {
                let _ = ready.send(Err(anyhow::anyhow!(
                    "MFT asynchrone sans générateur d'événements : {e}"
                )));
                return;
            }
        }
    } else {
        drop(events_tx);
    }
    let _ = ready.send(Ok(info));
    let mut state = EncodeState {
        mft,
        config,
        stats: EncoderStats::default(),
        in_flight: VecDeque::new(),
    };
    if is_async {
        state.run_async(&rx, &mut *sink);
        // SAFETY: arrêt du MFT asynchrone : débloque le fil d'événements
        // (MF_E_SHUTDOWN) ; plus aucun appel n'est fait ensuite.
        if let Ok(shutdown) = state.mft.transform.cast::<IMFShutdown>() {
            let _ = unsafe { shutdown.Shutdown() };
        }
    } else {
        state.run_sync(&rx, &mut *sink);
    }
    if let Some(activate) = state.mft.activate.take() {
        // SAFETY: plus aucun appel au MFT après ceci ; libère les
        // ressources du MFT matériel comme le demande Media Foundation.
        let _ = unsafe { activate.ShutdownObject() };
    }
    let _ = done.send(state.stats.clone());
}

fn event_thread(generator: SendCom<IMFMediaEventGenerator>, tx: Sender<Msg>) {
    let _com = ComGuard::mta();
    loop {
        // SAFETY: appel bloquant sur le générateur d'un MFT vivant (retenu
        // par cette enveloppe) ; rend une erreur après `Shutdown`.
        let event = unsafe {
            generator
                .get()
                .GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0))
        };
        match event {
            Ok(event) => {
                // SAFETY: lecture du type d'un événement vivant.
                let kind = unsafe { event.GetType() }.unwrap_or(0);
                if tx.send(Msg::Event(kind)).is_err() {
                    return;
                }
            }
            Err(e) => {
                let _ = tx.send(Msg::EventsEnded(format!("{e}")));
                return;
            }
        }
    }
}

enum Fed {
    Accepted,
    NotAccepting(InputFrame),
}

struct EncodeState {
    mft: Mft,
    config: EncoderConfig,
    stats: EncoderStats,
    /// Images confiées au MFT et pas encore rendues (dans l'ordre).
    in_flight: VecDeque<InputFrame>,
}

impl EncodeState {
    fn feed(&mut self, frame: InputFrame) -> anyhow::Result<Fed> {
        let d = frame_duration(self.config.fps);
        let time = frame.id as i64 * d;
        let sample = match &frame.data {
            FrameData::Gpu(t) => texture_sample(t.get(), time, d)?,
            FrameData::Cpu(v) => memory_sample(v, time, d)?,
        };
        if frame.id == 0
            && let Some(c) = &self.mft.codec
        {
            // SAFETY: réglage ponctuel sur un MFT vivant.
            let _ = unsafe { c.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &variant_u32(1)) };
        }
        // SAFETY: échantillon complet, MFT en cours de flux.
        match unsafe { self.mft.transform.ProcessInput(0, &sample, 0) } {
            Ok(()) => {
                self.in_flight.push_back(frame);
                Ok(Fed::Accepted)
            }
            Err(e) if e.code() == MF_E_NOTACCEPTING => {
                self.stats.not_accepting += 1;
                Ok(Fed::NotAccepting(frame))
            }
            Err(e) => {
                self.stats.input_errors += 1;
                bail!("ProcessInput : {e}")
            }
        }
    }

    /// Un `ProcessOutput`, avec renégociation si le MFT change de type.
    /// `true` si une image est sortie.
    fn pull(&mut self, sink: &mut dyn FnMut(EncoderEvent)) -> anyhow::Result<bool> {
        loop {
            match process_output(&self.mft.transform)? {
                Output::NeedMoreInput => return Ok(false),
                Output::StreamChange => {
                    self.stats.stream_changes += 1;
                    // SAFETY: renégociation du type de sortie proposé.
                    unsafe {
                        let t = self.mft.transform.GetOutputAvailableType(0, 0)?;
                        self.mft.transform.SetOutputType(0, &t, 0)?;
                    }
                }
                Output::Sample(sample) => {
                    let (data, time, clean) = sample_bytes(&sample)?;
                    let encoded_ns = host_ns();
                    let id = id_from_time(time, self.config.fps);
                    // Images confiées avant celle-ci et jamais rendues :
                    // sautées par le MFT (pas de réordonnancement attendu).
                    while let Some(front) = self.in_flight.front() {
                        if front.id < id {
                            let lost = front.id;
                            self.in_flight.pop_front();
                            sink(EncoderEvent::Dropped {
                                id: lost,
                                by_mft: true,
                            });
                        } else {
                            break;
                        }
                    }
                    if self.in_flight.front().is_some_and(|f| f.id == id) {
                        self.in_flight.pop_front();
                    }
                    let (idr, sps, slices) = h264::analyse(&data);
                    sink(EncoderEvent::Frame(EncodedFrame {
                        id,
                        data,
                        keyframe: clean || idr,
                        idr,
                        sps,
                        slices,
                        encoded_ns,
                        time,
                    }));
                    return Ok(true);
                }
            }
        }
    }

    /// Encode une image (MFT synchrone), puis vide les sorties prêtes.
    fn encode_sync(&mut self, frame: InputFrame, sink: &mut dyn FnMut(EncoderEvent)) {
        let id = frame.id;
        let result = match self.feed(frame) {
            // Sorties en attente : on les vide, puis on renvoie la même
            // image une fois.
            Ok(Fed::NotAccepting(frame)) => {
                self.drain_outputs(sink);
                self.feed(frame)
            }
            other => other,
        };
        match result {
            Ok(Fed::Accepted) => {}
            Ok(Fed::NotAccepting(_)) => {
                sink(EncoderEvent::Dropped { id, by_mft: false });
            }
            Err(e) => {
                sink(EncoderEvent::Error(format!("image {id} : {e:#}")));
                sink(EncoderEvent::Dropped { id, by_mft: false });
            }
        }
        self.drain_outputs(sink);
    }

    /// MFT synchrone (encodeur logiciel) : la file d'entrée est bornée
    /// comme en asynchrone. Un encodeur plus lent que la capture voit ses
    /// images les plus anciennes jetées (comptées « file de l'encodeur »)
    /// au lieu de s'accumuler sans fin dans le canal.
    fn run_sync(&mut self, rx: &Receiver<Msg>, sink: &mut dyn FnMut(EncoderEvent)) {
        let mut queue: VecDeque<InputFrame> = VecDeque::new();
        loop {
            // Attente seulement si rien n'est en file ; sinon on relève ce
            // qui est arrivé pendant l'encodage précédent.
            let first = if queue.is_empty() {
                match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                }
            } else {
                None
            };
            let mut stop = false;
            for msg in first.into_iter().chain(rx.try_iter()) {
                match msg {
                    Msg::Frame(frame) => queue.push_back(frame),
                    Msg::Stop => stop = true,
                    Msg::Event(_) | Msg::EventsEnded(_) => {}
                }
            }
            while queue.len() > MAX_QUEUE {
                if let Some(old) = queue.pop_front() {
                    sink(EncoderEvent::Dropped {
                        id: old.id,
                        by_mft: false,
                    });
                }
            }
            self.stats.max_queue = self.stats.max_queue.max(queue.len());
            if stop {
                while let Some(frame) = queue.pop_front() {
                    self.encode_sync(frame, sink);
                }
                // SAFETY: fin de flux puis vidage d'un MFT vivant.
                unsafe {
                    let _ = self
                        .mft
                        .transform
                        .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                    let _ = self
                        .mft
                        .transform
                        .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
                }
                self.drain_outputs(sink);
                self.stats.drain_complete = true;
                return;
            }
            if let Some(frame) = queue.pop_front() {
                self.encode_sync(frame, sink);
            }
        }
    }

    fn drain_outputs(&mut self, sink: &mut dyn FnMut(EncoderEvent)) {
        loop {
            match self.pull(sink) {
                Ok(true) => {}
                Ok(false) => return,
                Err(e) => {
                    self.stats.output_errors += 1;
                    sink(EncoderEvent::Error(format!("sortie : {e:#}")));
                    return;
                }
            }
        }
    }

    fn run_async(&mut self, rx: &Receiver<Msg>, sink: &mut dyn FnMut(EncoderEvent)) {
        let mut need = 0u32;
        let mut queue: VecDeque<InputFrame> = VecDeque::new();
        let mut stopping = false;
        let mut drain_sent = false;
        let mut deadline: Option<Instant> = None;
        loop {
            let msg = match deadline {
                Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                    Ok(m) => m,
                    Err(RecvTimeoutError::Timeout) => {
                        sink(EncoderEvent::Error(
                            "vidage de l'encodeur non terminé en 3 s".into(),
                        ));
                        return;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match rx.recv() {
                    Ok(m) => m,
                    Err(_) => return,
                },
            };
            match msg {
                Msg::Frame(frame) => {
                    if stopping {
                        sink(EncoderEvent::Dropped {
                            id: frame.id,
                            by_mft: false,
                        });
                        continue;
                    }
                    queue.push_back(frame);
                    while queue.len() > MAX_QUEUE {
                        if let Some(old) = queue.pop_front() {
                            sink(EncoderEvent::Dropped {
                                id: old.id,
                                by_mft: false,
                            });
                        }
                    }
                    self.stats.max_queue = self.stats.max_queue.max(queue.len());
                }
                Msg::Event(kind) if kind == METransformNeedInput.0 as u32 => {
                    self.stats.need_input_events += 1;
                    need += 1;
                }
                Msg::Event(kind) if kind == METransformHaveOutput.0 as u32 => {
                    self.stats.have_output_events += 1;
                    if let Err(e) = self.pull(sink) {
                        self.stats.output_errors += 1;
                        sink(EncoderEvent::Error(format!("sortie : {e:#}")));
                    }
                }
                Msg::Event(kind) if kind == METransformDrainComplete.0 as u32 => {
                    if drain_sent {
                        self.stats.drain_complete = true;
                        return;
                    }
                }
                Msg::Event(_) => {}
                Msg::EventsEnded(reason) => {
                    sink(EncoderEvent::Error(format!(
                        "fin des événements du MFT : {reason}"
                    )));
                    return;
                }
                Msg::Stop => {
                    stopping = true;
                    deadline = Some(Instant::now() + Duration::from_secs(3));
                }
            }
            while need > 0
                && let Some(frame) = queue.pop_front()
            {
                let id = frame.id;
                need -= 1;
                match self.feed(frame) {
                    Ok(Fed::Accepted) => {}
                    Ok(Fed::NotAccepting(_)) => {
                        sink(EncoderEvent::Dropped { id, by_mft: false });
                    }
                    Err(e) => {
                        sink(EncoderEvent::Error(format!("image {id} : {e:#}")));
                        sink(EncoderEvent::Dropped { id, by_mft: false });
                    }
                }
            }
            if stopping && queue.is_empty() && !drain_sent {
                drain_sent = true;
                // SAFETY: fin de flux et vidage d'un MFT vivant ; la fin
                // est annoncée par `METransformDrainComplete`.
                unsafe {
                    let _ = self
                        .mft
                        .transform
                        .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                    if self
                        .mft
                        .transform
                        .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
    }
}
