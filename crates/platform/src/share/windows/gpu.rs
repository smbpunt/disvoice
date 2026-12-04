//! Direct3D 11 pour la capture : périphérique partagé avec
//! Windows.Graphics.Capture, conversion BGRA → NV12 à la taille voulue par
//! le processeur vidéo du GPU, puis relecture en mémoire ([`VideoFrame`]).
//!
//! Le contexte immédiat n'est pas libre de fil : le périphérique est créé
//! avec la protection multithread (`ID3D11Multithread`), et la conversion
//! est de plus sérialisée par son propre verrou (`capture/frames.rs`).
//! Couleurs : RVB pleine échelle en entrée, YUV BT.709 plage limitée en
//! sortie.
//!
//! Texture d'entrée du processeur vidéo : `D3D11_BIND_RENDER_TARGET` et
//! `D3D11_USAGE_DEFAULT` suffisent. La documentation de
//! `CreateVideoProcessorInputView` admet toute combinaison qui comprend
//! `RENDER_TARGET`, `DECODER`, `VIDEO_ENCODER` ou `UNORDERED_ACCESS`, ou
//! aucun drapeau, sans multiéchantillonnage et en `USAGE_DEFAULT` ;
//! `SHADER_RESOURCE` n'y est pas exigé.

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError, VideoFrame};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC,
};
use windows::core::Interface as _;

use super::com::failed;
use super::nv12::{frame_from_planes, plane_len};

mod processor;

use self::processor::Processor;

/// Périphérique D3D11 matériel, avec prise en charge vidéo, protégé pour
/// l'usage multithread.
#[derive(Clone)]
pub(super) struct Gpu {
    pub(super) device: ID3D11Device,
    pub(super) context: ID3D11DeviceContext,
}

impl Gpu {
    pub(super) fn new() -> Result<Self, MediaError> {
        let mut device = None;
        let mut context = None;
        // SAFETY: création d'un périphérique matériel par défaut ; les
        // sorties sont des `Option` locales.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(failed("D3D11CreateDevice"))?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(MediaError::Codec("D3D11CreateDevice n'a rien rendu".into()));
        };
        let multithread: ID3D11Multithread = device.cast().map_err(failed("ID3D11Multithread"))?;
        // SAFETY: réglage d'un périphérique vivant : ses appels au contexte
        // immédiat sont désormais sérialisés.
        let _ = unsafe { multithread.SetMultithreadProtected(true) };
        Ok(Self { device, context })
    }

    /// Texture 2D simple : cible du GPU (`staging` faux) ou texture de
    /// relecture lisible par le processeur.
    pub(super) fn texture(
        &self,
        size: (u32, u32),
        format: DXGI_FORMAT,
        staging: bool,
    ) -> Result<ID3D11Texture2D, MediaError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: if staging {
                D3D11_USAGE_STAGING
            } else {
                D3D11_USAGE_DEFAULT
            },
            BindFlags: if staging {
                0
            } else {
                D3D11_BIND_RENDER_TARGET.0 as u32
            },
            CPUAccessFlags: if staging {
                D3D11_CPU_ACCESS_READ.0 as u32
            } else {
                0
            },
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: descripteur complet, aucune donnée initiale.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(failed("CreateTexture2D"))?;
        texture.ok_or_else(|| MediaError::Codec("CreateTexture2D n'a rien rendu".into()))
    }
}

/// Conversion d'une image capturée (BGRA) en image NV12 en mémoire.
pub(super) struct Converter {
    gpu: Gpu,
    /// Selon les tailles d'entrée et de sortie courantes.
    stage: Option<Stage>,
}

/// Ressources pour une taille d'entrée et une taille de sortie.
struct Stage {
    input: (u32, u32),
    output: FrameSize,
    processor: Processor,
    /// Copie de l'image capturée (les textures du système tournent).
    copy: ID3D11Texture2D,
    nv12: ID3D11Texture2D,
    staging: ID3D11Texture2D,
}

impl Converter {
    pub(super) fn new(gpu: Gpu) -> Self {
        Self { gpu, stage: None }
    }

    /// Le périphérique a-t-il été perdu (pilote mis à jour, carte retirée,
    /// `DXGI_ERROR_DEVICE_REMOVED`) ? Rien ne peut alors continuer.
    pub(super) fn device_lost(&self) -> bool {
        // SAFETY: simple lecture de l'état d'un périphérique vivant.
        unsafe { self.gpu.device.GetDeviceRemovedReason() }.is_err()
    }

    /// Prépare les textures et le processeur pour une copie de taille
    /// `input` convertie en `output` : appelé au démarrage pour qu'une
    /// erreur remonte à `start`, puis à chaque taille adoptée.
    pub(super) fn prepare(
        &mut self,
        input: (u32, u32),
        output: FrameSize,
    ) -> Result<(), MediaError> {
        self.stage(input, output).map(drop)
    }

    fn stage(&mut self, input: (u32, u32), output: FrameSize) -> Result<&Stage, MediaError> {
        let ready = self
            .stage
            .as_ref()
            .is_some_and(|stage| stage.input == input && stage.output == output);
        if !ready {
            self.stage = None;
            let out = (output.width(), output.height());
            let copy = self.gpu.texture(input, DXGI_FORMAT_B8G8R8A8_UNORM, false)?;
            let nv12 = self.gpu.texture(out, DXGI_FORMAT_NV12, false)?;
            let processor = Processor::new(&self.gpu, input, out, &copy, &nv12)?;
            self.stage = Some(Stage {
                input,
                output,
                processor,
                copy,
                nv12,
                staging: self.gpu.texture(out, DXGI_FORMAT_NV12, true)?,
            });
        }
        self.stage
            .as_ref()
            .ok_or_else(|| MediaError::Codec("conversion non préparée".into()))
    }

    /// Convertit la zone `visible` en haut à gauche de `source` en une
    /// image NV12 de taille `output`, mise à l'échelle. `input` est la
    /// taille de la copie (taille adoptée) ; `visible` y tient (voir
    /// `sizing::visible_region`).
    pub(super) fn convert(
        &mut self,
        source: &ID3D11Texture2D,
        (input, visible): ((u32, u32), (u32, u32)),
        output: FrameSize,
        timestamp: Duration,
    ) -> Result<VideoFrame, MediaError> {
        let context = self.gpu.context.clone();
        let stage = self.stage(input, output)?;
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: visible.0.min(input.0),
            bottom: visible.1.min(input.1),
            back: 1,
        };
        // SAFETY: textures vivantes du même périphérique ; la zone copiée
        // tient dans la source (bornée par l'appelant à sa taille) et dans
        // la copie (bornée ci-dessus).
        unsafe { context.CopySubresourceRegion(&stage.copy, 0, 0, 0, 0, source, 0, Some(&region)) };
        stage.processor.blit((region.right, region.bottom))?;
        // SAFETY: copie GPU vers la texture de relecture, de même taille et
        // de même format.
        unsafe { context.CopyResource(&stage.staging, &stage.nv12) };
        read_nv12(&context, &stage.staging, output, timestamp)
    }
}

/// Relit une texture NV12 de relecture en [`VideoFrame`].
fn read_nv12(
    context: &ID3D11DeviceContext,
    staging: &ID3D11Texture2D,
    size: FrameSize,
    timestamp: Duration,
) -> Result<VideoFrame, MediaError> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: texture de relecture verrouillée en lecture ; déverrouillée
    // avant de rendre la main dans tous les cas.
    unsafe { context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
        .map_err(failed("Map (NV12)"))?;
    let pitch = mapped.RowPitch as usize;
    let (width, rows) = (size.width() as usize, size.height() as usize);
    let lengths = plane_len(pitch, width, rows).zip(plane_len(pitch, width, rows / 2));
    let frame = match lengths {
        Some((luma_len, chroma_len)) if !mapped.pData.is_null() && pitch >= width => {
            // SAFETY: disposition documentée d'une texture NV12 verrouillée :
            // `rows` lignes de luminance de `pitch` octets, puis `rows / 2`
            // lignes de chrominance au même pas ; la dernière ligne de
            // chaque plan n'est lue que sur `width` octets.
            let (luma, chroma) = unsafe {
                let base = mapped.pData.cast::<u8>().cast_const();
                (
                    std::slice::from_raw_parts(base, luma_len),
                    std::slice::from_raw_parts(base.add(pitch * rows), chroma_len),
                )
            };
            frame_from_planes(size, timestamp, (luma, pitch), (chroma, pitch))
        }
        _ => Err(MediaError::Codec("texture NV12 illisible".into())),
    };
    // SAFETY: équilibre le `Map` réussi ; les tranches ne servent plus.
    unsafe { context.Unmap(staging, 0) };
    frame
}
