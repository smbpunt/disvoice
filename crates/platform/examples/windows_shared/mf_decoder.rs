//! Décodeur H.264 de Media Foundation (`CLSID_MSH264DecoderMFT`) pour les
//! exemples T21 (jetable) : MFT synchrone, faible latence, accéléré par le
//! GPU (DXVA) si on lui confie le périphérique D3D11, et relu en NV12 en
//! mémoire (pour l'affichage par `RenderImage`, comme T18).

#![allow(dead_code)]

use anyhow::Context as _;
use windows::Win32::Graphics::Direct3D11::{D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MSH264DecoderMFT, CODECAPI_AVLowLatencyMode, ICodecAPI, IMF2DBuffer, IMF2DBuffer2,
    IMFDXGIBuffer, IMFDXGIDeviceManager, IMFSample, IMFTransform, MF_E_NOTACCEPTING,
    MF_LOW_LATENCY, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_SUBTYPE, MF_SA_D3D11_AWARE,
    MF2DBuffer_LockFlags_Read, MFSampleExtension_CleanPoint, MFT_MESSAGE_COMMAND_DRAIN,
    MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_END_OF_STREAM,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFVideoFormat_H264,
    MFVideoFormat_NV12,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Interface as _;

use crate::d3d::Gpu;
use crate::measure::host_ns;
use crate::mf::{
    EncodedFrame, Output, device_manager, frame_duration, id_from_time, memory_sample,
    process_output, variant_bool, video_type,
};

/// Image décodée, NV12 en mémoire, plans contigus, pas = largeur, recadrée
/// à la taille d'origine.
pub struct DecodedFrame {
    pub id: u64,
    pub y: Vec<u8>,
    pub uv: Vec<u8>,
    pub decoded_ns: u64,
}

/// Bilan du décodeur : gestionnaire D3D accepté, sorties en textures GPU,
/// changements de format.
pub type DecoderSummary = (bool, Option<bool>, u32);

pub struct Decoder {
    mft: IMFTransform,
    _manager: Option<IMFDXGIDeviceManager>,
    width: u32,
    height: u32,
    fps: u32,
    /// Taille du tampon de sortie (alignée, ex. 1920 × 1088).
    frame_width: u32,
    frame_height: u32,
    stride: Option<u32>,
    /// Gestionnaire D3D accepté.
    pub d3d: bool,
    /// Sorties en textures du GPU (DXVA effectif), vu à la première image.
    pub gpu_output: Option<bool>,
    pub stream_changes: u32,
    pub not_accepting: u64,
}

impl Decoder {
    pub fn new(gpu: Option<&Gpu>, width: u32, height: u32, fps: u32) -> anyhow::Result<Self> {
        // SAFETY: MFT créé et configuré dans le fil (MTA) qui l'utilisera.
        unsafe {
            let mft: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)
                    .context("CoCreateInstance(CLSID_MSH264DecoderMFT)")?;
            let attrs = mft.GetAttributes().ok();
            if let Some(a) = &attrs {
                let _ = a.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            if let Ok(codec) = mft.cast::<ICodecAPI>() {
                let _ = codec.SetValue(&CODECAPI_AVLowLatencyMode, &variant_bool(true));
            }
            let mut manager = None;
            let aware = attrs
                .as_ref()
                .and_then(|a| a.GetUINT32(&MF_SA_D3D11_AWARE).ok())
                .unwrap_or(0)
                != 0;
            if let Some(gpu) = gpu
                && aware
            {
                let m = device_manager(gpu)?;
                if mft
                    .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, m.as_raw() as usize)
                    .is_ok()
                {
                    manager = Some(m);
                }
            }
            let input = video_type(&MFVideoFormat_H264, width, height, fps)?;
            mft.SetInputType(0, &input, 0)
                .context("SetInputType (H.264)")?;
            let mut decoder = Self {
                mft,
                d3d: manager.is_some(),
                _manager: manager,
                width,
                height,
                fps,
                frame_width: width,
                frame_height: height,
                stride: None,
                gpu_output: None,
                stream_changes: 0,
                not_accepting: 0,
            };
            decoder.set_nv12_output()?;
            decoder
                .mft
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            decoder
                .mft
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(decoder)
        }
    }

    pub fn summary(&self) -> DecoderSummary {
        (self.d3d, self.gpu_output, self.stream_changes)
    }

    /// Choisit NV12 parmi les sorties proposées.
    fn set_nv12_output(&mut self) -> anyhow::Result<()> {
        // SAFETY: parcours des types proposés par un MFT vivant.
        unsafe {
            let mut i = 0;
            loop {
                let t = self
                    .mft
                    .GetOutputAvailableType(0, i)
                    .context("pas de sortie NV12 proposée par le décodeur")?;
                i += 1;
                if t.GetGUID(&MF_MT_SUBTYPE).ok() != Some(MFVideoFormat_NV12) {
                    continue;
                }
                self.mft
                    .SetOutputType(0, &t, 0)
                    .context("SetOutputType (NV12)")?;
                if let Ok(size) = t.GetUINT64(&MF_MT_FRAME_SIZE) {
                    self.frame_width = (size >> 32) as u32;
                    self.frame_height = size as u32;
                }
                self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok();
                return Ok(());
            }
        }
    }

    pub fn decode(
        &mut self,
        frame: &EncodedFrame,
        out: &mut Vec<DecodedFrame>,
    ) -> anyhow::Result<()> {
        let d = frame_duration(self.fps);
        let sample = memory_sample(&frame.data, frame.id as i64 * d, d)?;
        if frame.keyframe {
            // SAFETY: attribut d'un échantillon neuf.
            let _ = unsafe { sample.SetUINT32(&MFSampleExtension_CleanPoint, 1) };
        }
        // SAFETY: échantillon complet, MFT en cours de flux.
        let first = unsafe { self.mft.ProcessInput(0, &sample, 0) };
        match first {
            Ok(()) => {}
            Err(e) if e.code() == MF_E_NOTACCEPTING => {
                self.not_accepting += 1;
                self.drain(out)?;
                // SAFETY: idem, après avoir vidé les sorties en attente.
                unsafe { self.mft.ProcessInput(0, &sample, 0) }
                    .context("ProcessInput (2e essai)")?;
            }
            Err(e) => return Err(e).context("ProcessInput"),
        }
        self.drain(out)
    }

    /// Fin de flux : rend les images encore retenues.
    pub fn flush(&mut self, out: &mut Vec<DecodedFrame>) -> anyhow::Result<()> {
        // SAFETY: fin de flux puis vidage d'un MFT vivant.
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        }
        self.drain(out)
    }

    fn drain(&mut self, out: &mut Vec<DecodedFrame>) -> anyhow::Result<()> {
        loop {
            match process_output(&self.mft)? {
                Output::NeedMoreInput => return Ok(()),
                Output::StreamChange => {
                    self.stream_changes += 1;
                    self.set_nv12_output()?;
                }
                Output::Sample(sample) => {
                    let decoded_ns = host_ns();
                    out.push(self.read(&sample, decoded_ns)?);
                }
            }
        }
    }

    fn read(&mut self, sample: &IMFSample, decoded_ns: u64) -> anyhow::Result<DecodedFrame> {
        let (w, h) = (self.width as usize, self.height as usize);
        // SAFETY: tampon verrouillé (Lock2D ou Lock) pendant la copie ; les
        // lectures restent dans `pas × hauteur du tampon × 3/2`.
        unsafe {
            let time = sample.GetSampleTime().unwrap_or(-1);
            let buffer = sample.GetBufferByIndex(0)?;
            let dxgi = buffer.cast::<IMFDXGIBuffer>().ok();
            self.gpu_output.get_or_insert(dxgi.is_some());
            // Hauteur du plan Y dans le tampon : celle de la texture pour
            // une sortie DXVA, celle du type de sortie sinon.
            let mut plane_height = self.frame_height as usize;
            if let Some(dxgi) = &dxgi {
                let mut raw = std::ptr::null_mut();
                if dxgi.GetResource(&ID3D11Texture2D::IID, &mut raw).is_ok() && !raw.is_null() {
                    let texture = ID3D11Texture2D::from_raw(raw);
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    texture.GetDesc(&mut desc);
                    plane_height = desc.Height as usize;
                }
            }
            let mut y = vec![0u8; w * h];
            let mut uv = vec![0u8; w * h / 2];
            let need = |pitch: usize| pitch * plane_height * 3 / 2;
            if let Ok(b2d) = buffer.cast::<IMF2DBuffer2>() {
                // Verrou qui rend aussi la taille du tampon : les lectures
                // sont vérifiées avant la copie.
                let (mut scan0, mut start) = (std::ptr::null_mut(), std::ptr::null_mut());
                let (mut pitch, mut len) = (0i32, 0u32);
                b2d.Lock2DSize(
                    MF2DBuffer_LockFlags_Read,
                    &mut scan0,
                    &mut pitch,
                    &mut start,
                    &mut len,
                )
                .context("Lock2DSize")?;
                let offset = (scan0 as usize).wrapping_sub(start as usize);
                let ok = pitch > 0
                    && (pitch as usize) >= w
                    && plane_height >= h
                    && scan0 >= start
                    && offset + need(pitch as usize) <= len as usize;
                if ok {
                    copy_planes(scan0, pitch as usize, plane_height, w, h, &mut y, &mut uv);
                }
                b2d.Unlock2D()?;
                anyhow::ensure!(
                    ok,
                    "tampon décodé trop petit ou inversé (pas {pitch}, {plane_height} lignes, {len} octets)"
                );
            } else if let Ok(b2d) = buffer.cast::<IMF2DBuffer>() {
                // Sans IMF2DBuffer2, la taille n'est pas lisible : on se fie
                // au pas et à la hauteur du tampon annoncés.
                let mut base = std::ptr::null_mut();
                let mut pitch = 0i32;
                b2d.Lock2D(&mut base, &mut pitch).context("Lock2D")?;
                let ok = pitch > 0 && (pitch as usize) >= w && plane_height >= h;
                if ok {
                    copy_planes(base, pitch as usize, plane_height, w, h, &mut y, &mut uv);
                }
                b2d.Unlock2D()?;
                anyhow::ensure!(
                    ok,
                    "tampon décodé trop petit ou inversé (pas {pitch} × {plane_height})"
                );
            } else {
                let mut base = std::ptr::null_mut();
                let mut len = 0u32;
                buffer.Lock(&mut base, None, Some(&mut len))?;
                // Pas négatif (image à l'envers) : refusé plus bas.
                let pitch = self
                    .stride
                    .map_or(self.frame_width as i64, |s| i64::from(s as i32));
                let enough = pitch >= w as i64 && len as usize >= need(pitch as usize);
                let pitch = pitch.max(0) as usize;
                if enough {
                    copy_planes(base, pitch, plane_height, w, h, &mut y, &mut uv);
                }
                buffer.Unlock()?;
                anyhow::ensure!(enough, "tampon décodé trop petit ({len} octets)");
            }
            Ok(DecodedFrame {
                id: id_from_time(time, self.fps),
                y,
                uv,
                decoded_ns,
            })
        }
    }
}

/// Copie (recadrée à `w` × `h`) des plans Y et UV d'un tampon NV12 de pas
/// `pitch` dont le plan Y compte `plane_height` lignes.
///
/// # Safety
///
/// `base` pointe sur au moins `pitch × plane_height × 3/2` octets lisibles,
/// `pitch ≥ w` et `plane_height ≥ h`.
unsafe fn copy_planes(
    base: *const u8,
    pitch: usize,
    plane_height: usize,
    w: usize,
    h: usize,
    y: &mut [u8],
    uv: &mut [u8],
) {
    // SAFETY: bornes garanties par l'appelant.
    unsafe {
        for row in 0..h {
            std::ptr::copy_nonoverlapping(base.add(row * pitch), y.as_mut_ptr().add(row * w), w);
        }
        let uv_base = base.add(pitch * plane_height);
        for row in 0..h / 2 {
            std::ptr::copy_nonoverlapping(
                uv_base.add(row * pitch),
                uv.as_mut_ptr().add(row * w),
                w,
            );
        }
    }
}
