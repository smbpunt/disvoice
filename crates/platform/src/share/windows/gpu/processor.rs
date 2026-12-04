//! Processeur vidéo de Direct3D 11 : mise à l'échelle et conversion d'une
//! texture BGRA en texture NV12, pour une taille d'entrée et une taille de
//! sortie données.

use std::mem::ManuallyDrop;

use disvoice_client_core::media::MediaError;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
    D3D11_VIDEO_PROCESSOR_COLOR_SPACE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Texture2D,
    ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_RATIONAL;
use windows::core::Interface as _;

use super::super::com::failed;
use super::Gpu;

/// Espace de couleur d'entrée : RVB pleine échelle (champs de bits :
/// Usage, RGB_Range, YCbCr_Matrix, YCbCr_xvYCC, Nominal_Range sur 2 bits).
const RGB_FULL: u32 = 0;

/// Espace de couleur de sortie : matrice BT.709 (bit 2), plage nominale
/// 16–235 (valeur 1 aux bits 4 et 5).
const YUV_709_LIMITED: u32 = 1 << 2 | 1 << 4;

/// Cadence annoncée au processeur (sans effet sur la conversion d'une
/// image isolée).
const NOMINAL_RATE: DXGI_RATIONAL = DXGI_RATIONAL {
    Numerator: 60,
    Denominator: 1,
};

/// Processeur prêt, avec ses vues sur la texture d'entrée et la texture
/// NV12 de sortie.
pub(super) struct Processor {
    video_context: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    input_view: ID3D11VideoProcessorInputView,
    output_view: ID3D11VideoProcessorOutputView,
}

fn rect(size: (u32, u32)) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: size.0 as i32,
        bottom: size.1 as i32,
    }
}

impl Processor {
    /// Prépare la conversion de `input` (BGRA, taille `input_size`) vers
    /// `output` (NV12, taille `output_size`), image entière.
    pub(super) fn new(
        gpu: &Gpu,
        input_size: (u32, u32),
        output_size: (u32, u32),
        input: &ID3D11Texture2D,
        output: &ID3D11Texture2D,
    ) -> Result<Self, MediaError> {
        let video_device: ID3D11VideoDevice =
            gpu.device.cast().map_err(failed("ID3D11VideoDevice"))?;
        let video_context: ID3D11VideoContext =
            gpu.context.cast().map_err(failed("ID3D11VideoContext"))?;
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: NOMINAL_RATE,
            InputWidth: input_size.0,
            InputHeight: input_size.1,
            OutputFrameRate: NOMINAL_RATE,
            OutputWidth: output_size.0,
            OutputHeight: output_size.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: création sur un périphérique vivant, descripteur complet.
        let (enumerator, processor) = unsafe {
            let enumerator = video_device
                .CreateVideoProcessorEnumerator(&content)
                .map_err(failed("CreateVideoProcessorEnumerator"))?;
            let processor = video_device
                .CreateVideoProcessor(&enumerator, 0)
                .map_err(failed("CreateVideoProcessor"))?;
            (enumerator, processor)
        };
        let (input_view, output_view) = views(&video_device, &enumerator, input, output)?;
        configure(&video_context, &processor, input_size, output_size);
        Ok(Self {
            video_context,
            processor,
            input_view,
            output_view,
        })
    }
}

/// Vues du processeur sur la texture d'entrée et la texture de sortie.
fn views(
    video_device: &ID3D11VideoDevice,
    enumerator: &ID3D11VideoProcessorEnumerator,
    input: &ID3D11Texture2D,
    output: &ID3D11Texture2D,
) -> Result<
    (
        ID3D11VideoProcessorInputView,
        ID3D11VideoProcessorOutputView,
    ),
    MediaError,
> {
    let input_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
        FourCC: 0,
        ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_VPIV {
                MipSlice: 0,
                ArraySlice: 0,
            },
        },
    };
    let output_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
        ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
        },
    };
    let mut input_view = None;
    let mut output_view = None;
    // SAFETY: descripteurs complets ; les vues visent deux textures vivantes
    // du même périphérique, retenues par l'appelant.
    unsafe {
        video_device
            .CreateVideoProcessorInputView(input, enumerator, &input_desc, Some(&mut input_view))
            .map_err(failed("CreateVideoProcessorInputView"))?;
        video_device
            .CreateVideoProcessorOutputView(
                output,
                enumerator,
                &output_desc,
                Some(&mut output_view),
            )
            .map_err(failed("CreateVideoProcessorOutputView"))?;
    }
    input_view
        .zip(output_view)
        .ok_or_else(|| MediaError::Codec("vues du processeur vidéo absentes".into()))
}

/// Espaces de couleur, format progressif et rectangles (image entière,
/// mise à l'échelle vers la sortie).
fn configure(
    video_context: &ID3D11VideoContext,
    processor: &ID3D11VideoProcessor,
    input_size: (u32, u32),
    output_size: (u32, u32),
) {
    // SAFETY: réglages d'un processeur vivant, structures locales lues
    // pendant l'appel seulement.
    unsafe {
        let input_space = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
            _bitfield: RGB_FULL,
        };
        let output_space = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
            _bitfield: YUV_709_LIMITED,
        };
        video_context.VideoProcessorSetStreamColorSpace(processor, 0, &input_space);
        video_context.VideoProcessorSetOutputColorSpace(processor, &output_space);
        video_context.VideoProcessorSetStreamFrameFormat(
            processor,
            0,
            D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
        );
        let source = rect(input_size);
        let target = rect(output_size);
        video_context.VideoProcessorSetStreamSourceRect(processor, 0, true, Some(&source));
        video_context.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&target));
        video_context.VideoProcessorSetOutputTargetRect(processor, true, Some(&target));
    }
}

impl Processor {
    /// Convertit la zone `source` (en haut à gauche) de l'entrée dans toute
    /// la sortie.
    pub(super) fn blit(&self, source: (u32, u32)) -> Result<(), MediaError> {
        let source = rect(source);
        // SAFETY: réglage d'un processeur vivant ; rectangle local lu
        // pendant l'appel.
        unsafe {
            self.video_context.VideoProcessorSetStreamSourceRect(
                &self.processor,
                0,
                true,
                Some(&source),
            );
        }
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(self.input_view.clone())),
            ..Default::default()
        };
        // SAFETY: processeur et vues vivants ; `pInputSurface` retient une
        // référence (le `clone` ci-dessus) que `D3D11_VIDEO_PROCESSOR_STREAM`
        // ne libère pas : elle est relâchée une fois, juste après l'appel.
        let result = unsafe {
            let result = self.video_context.VideoProcessorBlt(
                &self.processor,
                &self.output_view,
                0,
                std::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result
        };
        result.map_err(failed("VideoProcessorBlt"))
    }
}
