//! Direct3D 11 video processor: scaling and conversion of a
//! BGRA texture into an NV12 texture, for a given input size and
//! output size.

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

/// Input colour space: full-range RGB (bit fields:
/// Usage, RGB_Range, YCbCr_Matrix, YCbCr_xvYCC, Nominal_Range on 2 bits).
const RGB_FULL: u32 = 0;

/// Output colour space: BT.709 matrix (bit 2), nominal range
/// 16–235 (value 1 at bits 4 and 5).
const YUV_709_LIMITED: u32 = 1 << 2 | 1 << 4;

/// Frame rate announced to the processor (no effect on the conversion of a
/// single frame).
const NOMINAL_RATE: DXGI_RATIONAL = DXGI_RATIONAL {
    Numerator: 60,
    Denominator: 1,
};

/// Ready processor, with its views on the input texture and the
/// NV12 output texture.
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
    /// Prepares the conversion from `input` (BGRA, size `input_size`) to
    /// `output` (NV12, size `output_size`), whole frame.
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
        // SAFETY: creation on a live device, complete descriptor.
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

/// Processor views on the input texture and the output texture.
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
    // SAFETY: complete descriptors; the views target two live textures
    // of the same device, retained by the caller.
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

/// Colour spaces, progressive format and rectangles (whole frame,
/// scaled to the output).
fn configure(
    video_context: &ID3D11VideoContext,
    processor: &ID3D11VideoProcessor,
    input_size: (u32, u32),
    output_size: (u32, u32),
) {
    // SAFETY: settings on a live processor, local structures read
    // during the call only.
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
    /// Converts the `source` area (top left) of the input into the whole
    /// output.
    pub(super) fn blit(&self, source: (u32, u32)) -> Result<(), MediaError> {
        let source = rect(source);
        // SAFETY: setting on a live processor; local rectangle read
        // during the call.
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
        // SAFETY: live processor and views; `pInputSurface` retains a
        // reference (the `clone` above) that `D3D11_VIDEO_PROCESSOR_STREAM`
        // does not release: it is released once, right after the call.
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
