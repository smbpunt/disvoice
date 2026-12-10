//! Processing of each captured frame, on the system thread that
//! brings it: pacing, stable size, NV12 conversion, sending to the pipeline.
//!
//! An error on a frame is logged at `warn` the first time,
//! then at `debug`; a lost graphics device stops the capture.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use disvoice_client_core::media::{CaptureRequest, Delivery, FrameSink, FrameSize, MediaError};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool};
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Direct3D11::{D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::core::Interface as _;

use super::super::com::failed;
use super::super::gpu::Converter;
use super::super::pacing::FramePacer;
use super::super::sizing::{even_size, output_size, visible_region};
use super::super::stable_size::StableSize;
use super::super::ticks::from_ticks;
use super::StopReason;
use super::session::{AgileDevice, PIXEL_FORMAT, POOL_BUFFERS};

/// What the frame handler keeps between two frames.
pub(super) struct Frames {
    state: Mutex<FrameState>,
    device: AgileDevice,
    sink: FrameSink,
    max_size: FrameSize,
    stop: Sender<StopReason>,
    /// An error has already been logged at `warn`.
    warned: AtomicBool,
}

struct FrameState {
    converter: Converter,
    pacer: FramePacer,
    /// Size followed once stable.
    size: StableSize,
    /// Current size of the pool's textures (the adopted size).
    pool_size: (u32, u32),
    /// Instant of the first frame (system clock, 100 ns).
    origin: Option<i64>,
}

impl Frames {
    /// Prepares the conversion for the source's starting size: an
    /// error (video processor absent…) comes up here, hence at `start`.
    pub(super) fn new(
        mut converter: Converter,
        device: AgileDevice,
        request: CaptureRequest,
        initial: SizeInt32,
        (sink, stop): (FrameSink, Sender<StopReason>),
    ) -> Result<Self, MediaError> {
        let adopted = even_size(initial.Width, initial.Height);
        converter.prepare(
            adopted,
            output_size(adopted.0, adopted.1, request.max_size)?,
        )?;
        Ok(Self {
            state: Mutex::new(FrameState {
                converter,
                pacer: FramePacer::new(request.frame_rate),
                size: StableSize::new(adopted),
                pool_size: adopted,
                origin: None,
            }),
            device,
            sink,
            max_size: request.max_size,
            stop,
            warned: AtomicBool::new(false),
        })
    }

    /// System callback: processes the frame, logs a failure.
    pub(super) fn handle(&self, pool: &Direct3D11CaptureFramePool) {
        let Err(error) = self.on_frame(pool) else {
            return;
        };
        let lost = self
            .state
            .lock()
            .map_or(true, |state| state.converter.device_lost());
        if lost {
            tracing::warn!("graphics device lost ({error}): capture stopped");
            let _ = self.stop.send(StopReason::DeviceLost);
        } else if !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!("captured frame lost: {error} (the next ones at debug)");
        } else {
            tracing::debug!("captured frame lost: {error}");
        }
    }

    /// Processes a frame brought by the system.
    fn on_frame(&self, pool: &Direct3D11CaptureFramePool) -> Result<(), MediaError> {
        let frame = pool.TryGetNextFrame().map_err(failed("TryGetNextFrame"))?;
        let content = frame.ContentSize().map_err(failed("ContentSize"))?;
        let time = frame
            .SystemRelativeTime()
            .map_err(failed("SystemRelativeTime"))?
            .Duration;
        let mut state = self
            .state
            .lock()
            .map_err(|_| MediaError::Codec("état de la capture empoisonné".into()))?;
        if content.Width <= 0 || content.Height <= 0 {
            // Minimised window: nothing to show.
            return Ok(());
        }
        let origin = *state.origin.get_or_insert(time);
        let at = from_ticks(time - origin);
        let adopted = state
            .size
            .observe(even_size(content.Width, content.Height), at);
        if adopted != state.pool_size {
            // New stable size: pool at this size, for the
            // following frames.
            let size = SizeInt32 {
                Width: adopted.0 as i32,
                Height: adopted.1 as i32,
            };
            pool.Recreate(&self.device.0, PIXEL_FORMAT, POOL_BUFFERS, size)
                .map_err(failed("Recreate"))?;
            state.pool_size = adopted;
        }
        if !state.pacer.admit(at) {
            return Ok(());
        }
        let (texture, desc) = frame_texture(&frame)?;
        let visible = visible_region(
            (content.Width, content.Height),
            (desc.Width, desc.Height),
            adopted,
        );
        let output = output_size(adopted.0, adopted.1, self.max_size)?;
        let video = state
            .converter
            .convert(&texture, (adopted, visible), output, at)?;
        drop(state);
        drop(frame);
        if self.sink.push(video) == Delivery::Closed {
            let _ = self.stop.send(StopReason::SinkClosed);
        }
        Ok(())
    }
}

/// D3D11 texture of a captured frame, and its descriptor. It belongs
/// to the pool: valid as long as `frame` is not dropped.
fn frame_texture(
    frame: &Direct3D11CaptureFrame,
) -> Result<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC), MediaError> {
    let access: IDirect3DDxgiInterfaceAccess = frame
        .Surface()
        .and_then(|surface| surface.cast())
        .map_err(failed("surface de l'image"))?;
    // SAFETY: DXGI interface of the surface of a live frame.
    let texture: ID3D11Texture2D =
        unsafe { access.GetInterface() }.map_err(failed("texture de l'image"))?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: fills the descriptor of a live texture.
    unsafe { texture.GetDesc(&mut desc) };
    Ok((texture, desc))
}
