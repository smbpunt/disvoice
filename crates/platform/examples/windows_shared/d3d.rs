//! Direct3D 11 pour les exemples T21 (jetable) : périphérique partagé entre
//! la capture, la conversion et Media Foundation ; conversion BGRA → NV12 par
//! le processeur vidéo du GPU ; envoi et relecture d'images NV12.
//!
//! Le contexte immédiat n'est pas libre de fil : le périphérique est créé
//! avec la protection multithread (`ID3D11Multithread`), qui sérialise ses
//! appels entre la capture (fil du système), l'encodeur et le décodeur
//! Media Foundation.

#![allow(dead_code)]

use std::mem::ManuallyDrop;

use anyhow::{Context as _, bail};
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_MAP_READ, D3D11_MAP_WRITE, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEX2D_VPIV,
    D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread, ID3D11Resource, ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_DESC, IDXGIDevice};
use windows::core::Interface as _;

/// Périphérique D3D11 matériel, protégé pour l'usage multithread.
#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// Nom de l'adaptateur et identifiant du fabricant.
    pub adapter: String,
    pub vendor_id: u32,
}

impl Gpu {
    pub fn new() -> anyhow::Result<Self> {
        let levels: [D3D_FEATURE_LEVEL; 4] = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let mut device = None;
        let mut context = None;
        // SAFETY: création d'un périphérique matériel par défaut ; les
        // pointeurs de sortie sont des `Option` locales.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .context("D3D11CreateDevice (matériel, prise en charge vidéo)")?;
        let (Some(device), Some(context)) = (device, context) else {
            bail!("D3D11CreateDevice n'a rendu ni périphérique ni contexte");
        };
        // SAFETY: interface obtenue du périphérique vivant ; la protection
        // multithread sérialise les appels au contexte immédiat.
        unsafe {
            let mt: ID3D11Multithread = device
                .cast()
                .context("ID3D11Multithread (Windows 10 ou plus récent)")?;
            let _ = mt.SetMultithreadProtected(true);
        }
        // SAFETY: lecture du descripteur de l'adaptateur du périphérique.
        let (adapter, vendor_id) = unsafe {
            let dxgi: IDXGIDevice = device.cast()?;
            let adapter = dxgi.GetAdapter()?;
            let desc: DXGI_ADAPTER_DESC = adapter.GetDesc()?;
            let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(128);
            (
                String::from_utf16_lossy(&desc.Description[..end]),
                desc.VendorId,
            )
        };
        Ok(Self {
            device,
            context,
            adapter,
            vendor_id,
        })
    }

    /// Texture 2D simple (un seul niveau, pas de tableau).
    pub fn texture(
        &self,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        staging: bool,
    ) -> anyhow::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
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
            } else if format == DXGI_FORMAT_NV12 {
                // Sortie du processeur vidéo, entrée de l'encodeur.
                D3D11_BIND_RENDER_TARGET.0 as u32
            } else {
                (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
            },
            CPUAccessFlags: if staging {
                (D3D11_CPU_ACCESS_READ.0 | D3D11_CPU_ACCESS_WRITE.0) as u32
            } else {
                0
            },
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: descripteur valide, aucune donnée initiale.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .with_context(|| format!("CreateTexture2D {width}x{height} {format:?}"))?;
        texture.context("CreateTexture2D n'a rien rendu")
    }
}

/// Dimensions d'une texture.
pub fn texture_size(texture: &ID3D11Texture2D) -> (u32, u32) {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: remplit le descripteur d'une texture vivante.
    unsafe { texture.GetDesc(&mut desc) };
    (desc.Width, desc.Height)
}

// ---------------------------------------------------------------------------
// Conversion BGRA → NV12 par le processeur vidéo
// ---------------------------------------------------------------------------

/// Convertit une texture BGRA de taille quelconque en NV12 de taille fixe,
/// image entière, proportions gardées (bandes noires).
pub struct Converter {
    gpu: Gpu,
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    out_width: u32,
    out_height: u32,
    /// Selon la taille d'entrée courante.
    input: Option<ConverterInput>,
}

struct ConverterInput {
    width: u32,
    height: u32,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// Copie de l'image capturée (les textures du système tournent).
    copy: ID3D11Texture2D,
    view: ID3D11VideoProcessorInputView,
}

impl Converter {
    pub fn new(gpu: &Gpu, out_width: u32, out_height: u32) -> anyhow::Result<Self> {
        Ok(Self {
            video_device: gpu.device.cast().context("ID3D11VideoDevice")?,
            video_context: gpu.context.cast().context("ID3D11VideoContext")?,
            gpu: gpu.clone(),
            out_width,
            out_height,
            input: None,
        })
    }

    fn prepare(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        if self
            .input
            .as_ref()
            .is_some_and(|i| i.width == width && i.height == height)
        {
            return Ok(());
        }
        self.input = None;
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: width,
            InputHeight: height,
            OutputFrameRate: rate,
            OutputWidth: self.out_width,
            OutputHeight: self.out_height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: appels au processeur vidéo d'un périphérique vivant, avec
        // des descripteurs complets ; les vues visent des textures créées ici.
        unsafe {
            let enumerator = self
                .video_device
                .CreateVideoProcessorEnumerator(&content)
                .context("CreateVideoProcessorEnumerator")?;
            let processor = self
                .video_device
                .CreateVideoProcessor(&enumerator, 0)
                .context("CreateVideoProcessor")?;
            let copy = self
                .gpu
                .texture(width, height, DXGI_FORMAT_B8G8R8A8_UNORM, false)?;
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPIV {
                        MipSlice: 0,
                        ArraySlice: 0,
                    },
                },
            };
            let resource: ID3D11Resource = copy.cast()?;
            let mut view = None;
            self.video_device
                .CreateVideoProcessorInputView(&resource, &enumerator, &desc, Some(&mut view))
                .context("CreateVideoProcessorInputView")?;
            let view = view.context("vue d'entrée absente")?;
            // Espaces de couleur : RVB pleine échelle en entrée, YUV BT.601
            // pleine échelle en sortie (ce que relit `nv12_to_bgra`).
            // Champs de bits : Usage(1) RGB_Range(1) YCbCr_Matrix(1)
            // YCbCr_xvYCC(1) Nominal_Range(2).
            let input_space = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
            let output_space = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 2 << 4 };
            self.video_context
                .VideoProcessorSetStreamColorSpace(&processor, 0, &input_space);
            self.video_context
                .VideoProcessorSetOutputColorSpace(&processor, &output_space);
            // Image entière, proportions gardées, centrée.
            let (dw, dh) = fit(width, height, self.out_width, self.out_height);
            let left = ((self.out_width - dw) / 2) as i32;
            let top = ((self.out_height - dh) / 2) as i32;
            let dest = RECT {
                left,
                top,
                right: left + dw as i32,
                bottom: top + dh as i32,
            };
            self.video_context
                .VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&dest));
            let source = RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            };
            self.video_context.VideoProcessorSetStreamSourceRect(
                &processor,
                0,
                true,
                Some(&source),
            );
            self.video_context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            self.input = Some(ConverterInput {
                width,
                height,
                enumerator,
                processor,
                copy,
                view,
            });
        }
        Ok(())
    }

    /// Convertit `source` (BGRA, `width` × `height` utiles) dans `target`
    /// (NV12 aux dimensions de sortie).
    pub fn convert(
        &mut self,
        source: &ID3D11Texture2D,
        width: u32,
        height: u32,
        target: &ID3D11Texture2D,
    ) -> anyhow::Result<()> {
        self.prepare(width, height)?;
        let Some(input) = self.input.as_ref() else {
            bail!("processeur vidéo non préparé");
        };
        // SAFETY: textures vivantes du même périphérique ; la vue de sortie
        // est libérée à la fin du bloc ; `pInputSurface` (ManuallyDrop) est
        // relâché explicitement après `VideoProcessorBlt`.
        unsafe {
            let region = windows::Win32::Graphics::Direct3D11::D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: width,
                bottom: height,
                back: 1,
            };
            let src: ID3D11Resource = source.cast()?;
            let dst: ID3D11Resource = input.copy.cast()?;
            self.gpu
                .context
                .CopySubresourceRegion(&dst, 0, 0, 0, 0, &src, 0, Some(&region));
            let out_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let target_resource: ID3D11Resource = target.cast()?;
            let mut out_view: Option<ID3D11VideoProcessorOutputView> = None;
            self.video_device
                .CreateVideoProcessorOutputView(
                    &target_resource,
                    &input.enumerator,
                    &out_desc,
                    Some(&mut out_view),
                )
                .context("CreateVideoProcessorOutputView (NV12)")?;
            let out_view = out_view.context("vue de sortie absente")?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(Some(input.view.clone())),
                ..Default::default()
            };
            let result = self.video_context.VideoProcessorBlt(
                &input.processor,
                &out_view,
                0,
                std::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result.context("VideoProcessorBlt")?;
        }
        Ok(())
    }
}

/// Plus grand rectangle (pair) de proportions `w`/`h` dans `max_w` × `max_h`.
fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let (w, h) = (u64::from(w.max(1)), u64::from(h.max(1)));
    let (mw, mh) = (u64::from(max_w), u64::from(max_h));
    let (fw, fh) = if w * mh > h * mw {
        (mw, h * mw / w)
    } else {
        (w * mh / h, mh)
    };
    ((fw as u32).max(2) & !1, (fh as u32).max(2) & !1)
}

// ---------------------------------------------------------------------------
// Envoi et relecture d'images NV12
// ---------------------------------------------------------------------------

/// Copie d'une image NV12 en mémoire (plans contigus, pas = largeur) vers
/// une texture NV12 du GPU, par une texture de transfert.
pub struct Nv12Staging {
    gpu: Gpu,
    staging: ID3D11Texture2D,
    width: u32,
    height: u32,
}

impl Nv12Staging {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> anyhow::Result<Self> {
        Ok(Self {
            gpu: gpu.clone(),
            staging: gpu.texture(width, height, DXGI_FORMAT_NV12, true)?,
            width,
            height,
        })
    }

    /// Envoie `data` (NV12, `width * height * 3 / 2` octets) dans `target`.
    pub fn upload(&self, data: &[u8], target: &ID3D11Texture2D) -> anyhow::Result<()> {
        let (w, h) = (self.width as usize, self.height as usize);
        anyhow::ensure!(data.len() >= w * h * 3 / 2, "image NV12 trop courte");
        // SAFETY: texture de transfert verrouillée en écriture ; plan UV
        // situé à `RowPitch × hauteur` (disposition documentée de NV12) ;
        // écritures bornées à `w` octets par ligne.
        unsafe {
            let resource: ID3D11Resource = self.staging.cast()?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.gpu
                .context
                .Map(&resource, 0, D3D11_MAP_WRITE, 0, Some(&mut mapped))
                .context("Map (écriture NV12)")?;
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData.cast::<u8>();
            for row in 0..h + h / 2 {
                std::ptr::copy_nonoverlapping(data.as_ptr().add(row * w), base.add(row * pitch), w);
            }
            self.gpu.context.Unmap(&resource, 0);
            let dst: ID3D11Resource = target.cast()?;
            self.gpu.context.CopyResource(&dst, &resource);
        }
        Ok(())
    }

    /// Relit `source` (NV12 du GPU) dans `out` (plans contigus, pas =
    /// largeur).
    pub fn download(&self, source: &ID3D11Texture2D, out: &mut Vec<u8>) -> anyhow::Result<()> {
        let (w, h) = (self.width as usize, self.height as usize);
        out.resize(w * h * 3 / 2, 0);
        // SAFETY: copie GPU vers la texture de transfert, puis lecture
        // verrouillée bornée comme dans `upload`.
        unsafe {
            let resource: ID3D11Resource = self.staging.cast()?;
            let src: ID3D11Resource = source.cast()?;
            self.gpu.context.CopyResource(&resource, &src);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.gpu
                .context
                .Map(&resource, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .context("Map (lecture NV12)")?;
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData.cast::<u8>();
            for row in 0..h + h / 2 {
                std::ptr::copy_nonoverlapping(
                    base.add(row * pitch),
                    out.as_mut_ptr().add(row * w),
                    w,
                );
            }
            self.gpu.context.Unmap(&resource, 0);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// NV12 → BGRA (affichage par `RenderImage`, comme T18 sous Windows)
// ---------------------------------------------------------------------------

/// BT.601 pleine échelle, virgule fixe sur 16 bits (copie de T18).
pub fn nv12_to_bgra(y: &[u8], uv: &[u8], width: usize, height: usize, dst: &mut [u8]) {
    let w = width;
    let clamp = |x: i32| x.clamp(0, 255) as u8;
    for (pair_row, uv_line) in uv.chunks_exact(w).take(height / 2).enumerate() {
        for half in 0..2 {
            let row = pair_row * 2 + half;
            let y_line = &y[row * w..(row + 1) * w];
            let out_line = &mut dst[row * w * 4..(row + 1) * w * 4];
            for ((ys, uv), px4) in y_line
                .as_chunks::<2>()
                .0
                .iter()
                .zip(uv_line.as_chunks::<2>().0)
                .zip(out_line.as_chunks_mut::<8>().0)
            {
                let u = i32::from(uv[0]) - 128;
                let v = i32::from(uv[1]) - 128;
                let dr = (91_881 * v) >> 16;
                let dg = (22_554 * u + 46_802 * v) >> 16;
                let db = (116_130 * u) >> 16;
                for (i, &luma) in ys.iter().enumerate() {
                    let l = i32::from(luma);
                    px4[i * 4] = clamp(l + db);
                    px4[i * 4 + 1] = clamp(l - dg);
                    px4[i * 4 + 2] = clamp(l + dr);
                    px4[i * 4 + 3] = 255;
                }
            }
        }
    }
}
