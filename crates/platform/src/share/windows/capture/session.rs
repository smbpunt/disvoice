//! Windows.Graphics.Capture session on the shared source (`watched.rs`):
//! "free-threaded" frame pool, frame handler
//! (`frames.rs`) attached then removed.

use std::marker::PhantomData;

use disvoice_client_core::media::{CaptureRequest, FrameSink, MediaError};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::IAgileObject;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::core::{IInspectable, Interface as _};

use super::super::com::failed;
use super::super::gpu::{Converter, Gpu};
use super::super::ticks::frame_ticks;
use super::frames::Frames;
use super::stop::Stop;
use super::watched::{OneThread, Watched};

/// Format of the captured frames.
pub(super) const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Frames in the system pool.
pub(super) const POOL_BUFFERS: i32 = 2;

/// WinRT device, agile (checked at construction): usable
/// from the system thread that brings the frames.
pub(super) struct AgileDevice(pub(super) IDirect3DDevice);

// SAFETY: built only by `agile_device`, after checking that the
// object implements `IAgileObject` (usable from any thread,
// without marshaling).
unsafe impl Send for AgileDevice {}
// SAFETY: same; an agile object accepts concurrent calls.
unsafe impl Sync for AgileDevice {}

/// WinRT device that wraps the D3D11 device.
pub(super) fn agile_device(gpu: &Gpu) -> Result<AgileDevice, MediaError> {
    let dxgi: IDXGIDevice = gpu.device.cast().map_err(failed("IDXGIDevice"))?;
    // SAFETY: WinRT wrapper of a live DXGI device.
    let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
        .map_err(failed("CreateDirect3D11DeviceFromDXGIDevice"))?;
    inspectable
        .cast::<IAgileObject>()
        .map_err(failed("périphérique WinRT non agile"))?;
    Ok(AgileDevice(
        inspectable.cast().map_err(failed("IDirect3DDevice"))?,
    ))
}

/// Started capture session, stopped on the thread that started it. Only the
/// images leave it: their pool is free-threaded.
pub(super) struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    _here: OneThread,
}

impl Capture {
    /// Starts the capture of `source`; the frames go into `sink`. `stop`
    /// is told if the pipeline closes its queue or if the device is lost.
    pub(super) fn start(
        source: &Watched,
        request: CaptureRequest,
        sink: FrameSink,
        stop: Stop,
    ) -> Result<Self, MediaError> {
        let size = source.size()?;
        let gpu = Gpu::new()?;
        let device = agile_device(&gpu)?;
        let (pool, session) = open(source, &device, size)?;
        configure(&session, request);
        let frames = Frames::new(Converter::new(gpu), device, request, size, (sink, stop))?;
        Self::attach(pool, session, frames)
    }

    /// Attaches the frame handler, then starts.
    /// On failure, what was attached is removed and the session
    /// closed: nothing stays hooked to the system.
    fn attach(
        pool: Direct3D11CaptureFramePool,
        session: GraphicsCaptureSession,
        frames: Frames,
    ) -> Result<Self, MediaError> {
        let on_frame =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                if let Some(pool) = pool.as_ref() {
                    frames.handle(pool);
                }
                Ok(())
            });
        let frame_token = pool
            .FrameArrived(&on_frame)
            .map_err(failed("FrameArrived"))?;
        let capture = Self {
            pool,
            session,
            frame_token,
            _here: PhantomData,
        };
        if let Err(error) = capture.session.StartCapture() {
            capture.stop();
            return Err(failed("StartCapture")(error));
        }
        Ok(capture)
    }

    /// Stops the capture: no more frames are brought afterwards.
    pub(super) fn stop(self) {
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Pool of frames of this size, and the session, not started, that fills it
/// with those of `source`.
pub(super) fn open(
    source: &Watched,
    device: &AgileDevice,
    size: SizeInt32,
) -> Result<(Direct3D11CaptureFramePool, GraphicsCaptureSession), MediaError> {
    let pool =
        Direct3D11CaptureFramePool::CreateFreeThreaded(&device.0, PIXEL_FORMAT, POOL_BUFFERS, size)
            .map_err(failed("Direct3D11CaptureFramePool"))?;
    let session = source.session(&pool)?;
    Ok((pool, session))
}

/// Session settings; some only exist on recent Windows,
/// a refusal is harmless (logged).
fn configure(session: &GraphicsCaptureSession, request: CaptureRequest) {
    let interval = TimeSpan {
        Duration: frame_ticks(request.frame_rate),
    };
    let settings = [
        ("visible cursor", session.SetIsCursorCaptureEnabled(true)),
        ("no yellow border", session.SetIsBorderRequired(false)),
        ("minimum interval", session.SetMinUpdateInterval(interval)),
    ];
    for (name, result) in settings {
        if let Err(error) = result {
            tracing::debug!("capture setting \"{name}\" refused: {error}");
        }
    }
}
