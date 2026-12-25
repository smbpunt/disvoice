//! Direct3D 11 for the capture: device shared with
//! Windows.Graphics.Capture, BGRA → NV12 conversion at the wanted size by
//! the GPU's video processor, then read-back into memory ([`VideoFrame`]).
//!
//! The immediate context is not free-threaded: the device is created
//! with multithread protection (`ID3D11Multithread`), and the conversion
//! is furthermore serialised by its own lock (`capture/frames.rs`).
//! Colours: full-range RGB as input, limited-range BT.709 YUV as
//! output.
//!
//! Video processor input texture: `D3D11_BIND_RENDER_TARGET` and
//! `D3D11_USAGE_DEFAULT` are enough. The documentation of
//! `CreateVideoProcessorInputView` allows any combination that includes
//! `RENDER_TARGET`, `DECODER`, `VIDEO_ENCODER` or `UNORDERED_ACCESS`, or
//! no flag, without multisampling and with `USAGE_DEFAULT`;
//! `SHADER_RESOURCE` is not required.

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};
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

/// Hardware D3D11 device, with video support, protected for
/// multithreaded use.
#[derive(Clone)]
pub(super) struct Gpu {
    pub(super) device: ID3D11Device,
    pub(super) context: ID3D11DeviceContext,
}

impl Gpu {
    pub(super) fn new() -> Result<Self, MediaError> {
        let mut device = None;
        let mut context = None;
        // SAFETY: creation of a default hardware device; the
        // outputs are local `Option`s.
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
        // SAFETY: setting on a live device: its calls to the immediate
        // context are now serialised.
        let _ = unsafe { multithread.SetMultithreadProtected(true) };
        Ok(Self { device, context })
    }

    /// Plain 2D texture: GPU target (`staging` false) or CPU-readable
    /// read-back texture.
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
        // SAFETY: complete descriptor, no initial data.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(failed("CreateTexture2D"))?;
        texture.ok_or_else(|| MediaError::Codec("CreateTexture2D n'a rien rendu".into()))
    }
}

/// Conversion of a captured frame (BGRA) into an in-memory NV12 frame.
pub(super) struct Converter {
    gpu: Gpu,
    /// According to the current input and output sizes.
    stage: Option<Stage>,
}

/// Resources for an input size and an output size.
struct Stage {
    input: (u32, u32),
    output: FrameSize,
    processor: Processor,
    /// Copy of the captured frame (the system's textures rotate).
    copy: ID3D11Texture2D,
    nv12: ID3D11Texture2D,
    staging: ID3D11Texture2D,
}

impl Converter {
    pub(super) fn new(gpu: Gpu) -> Self {
        Self { gpu, stage: None }
    }

    /// Has the device been lost (driver updated, card removed,
    /// `DXGI_ERROR_DEVICE_REMOVED`)? Nothing can then continue.
    pub(super) fn device_lost(&self) -> bool {
        // SAFETY: simple read of a live device's state.
        unsafe { self.gpu.device.GetDeviceRemovedReason() }.is_err()
    }

    /// Prepares the textures and the processor for a copy of size
    /// `input` converted to `output`: called at startup so that an
    /// error comes up at `start`, then at each adopted size.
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

    /// Converts the `visible` area at the top left of `source` into an
    /// NV12 frame of size `output`, scaled. `input` is the
    /// size of the copy (adopted size); `visible` fits in it (see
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
        // SAFETY: live textures of the same device; the copied area
        // fits in the source (bounded by the caller to its size) and in
        // the copy (bounded above).
        unsafe { context.CopySubresourceRegion(&stage.copy, 0, 0, 0, 0, source, 0, Some(&region)) };
        stage.processor.blit((region.right, region.bottom))?;
        // SAFETY: GPU copy to the read-back texture, of the same size and
        // the same format.
        unsafe { context.CopyResource(&stage.staging, &stage.nv12) };
        read_nv12(&context, &stage.staging, output, timestamp)
    }
}

/// Reads an NV12 read-back texture into a [`VideoFrame`].
fn read_nv12(
    context: &ID3D11DeviceContext,
    staging: &ID3D11Texture2D,
    size: FrameSize,
    timestamp: Duration,
) -> Result<VideoFrame, MediaError> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: read-back texture locked for reading; unlocked
    // before handing control back in all cases.
    unsafe { context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
        .map_err(failed("Map (NV12)"))?;
    let pitch = mapped.RowPitch as usize;
    let (width, rows) = (size.width() as usize, size.height() as usize);
    let lengths = plane_len(pitch, width, rows).zip(plane_len(pitch, width, rows / 2));
    let frame = match lengths {
        Some((luma_len, chroma_len)) if !mapped.pData.is_null() && pitch >= width => {
            // SAFETY: documented layout of a locked NV12 texture:
            // `rows` luma rows of `pitch` bytes, then `rows / 2`
            // chroma rows at the same stride; the last row of
            // each plane is only read for `width` bytes.
            let (luma, chroma) = unsafe {
                let base = mapped.pData.cast::<u8>().cast_const();
                (
                    std::slice::from_raw_parts(base, luma_len),
                    std::slice::from_raw_parts(base.add(pitch * rows), chroma_len),
                )
            };
            frame_from_planes(
                size,
                (ColorRange::Limited, timestamp),
                (luma, pitch),
                (chroma, pitch),
            )
        }
        _ => Err(MediaError::Codec("texture NV12 illisible".into())),
    };
    // SAFETY: balances the successful `Map`; the slices are no longer used.
    unsafe { context.Unmap(staging, 0) };
    frame
}
