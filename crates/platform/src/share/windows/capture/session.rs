//! Windows.Graphics.Capture session: capture item (screen or
//! window), "free-threaded" frame pool, frame handlers
//! (`frames.rs`) and closing handlers attached then removed.

use std::sync::mpsc::Sender;

use disvoice_client_core::media::{CaptureRequest, FrameSink, MediaError};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Com::IAgileObject;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{IInspectable, Interface as _};

use super::super::com::failed;
use super::super::gpu::{Converter, Gpu};
use super::super::picker::Target;
use super::super::ticks::frame_ticks;
use super::StopReason;
use super::frames::Frames;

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
fn agile_device(gpu: &Gpu) -> Result<AgileDevice, MediaError> {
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

fn create_item(target: &Target) -> Result<GraphicsCaptureItem, MediaError> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(failed("fabrique GraphicsCaptureItem"))?;
    // SAFETY: screen handle found at opening, or window verified
    // at opening; a handle that has become invalid makes the call fail,
    // nothing more.
    unsafe {
        match target {
            Target::Monitor { handle, .. } => interop
                .CreateForMonitor(HMONITOR(*handle as *mut _))
                .map_err(failed("CreateForMonitor")),
            Target::Window { hwnd, .. } => interop
                .CreateForWindow(HWND(*hwnd as *mut _))
                .map_err(failed("CreateForWindow")),
        }
    }
}

/// Started capture session.
pub(super) struct Capture {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
}

impl Capture {
    /// Starts the capture of `target`; the frames go into `sink`. `stop`
    /// is notified if the pipeline closes its queue or if the window closes.
    pub(super) fn start(
        target: &Target,
        request: CaptureRequest,
        sink: FrameSink,
        stop: Sender<StopReason>,
    ) -> Result<Self, MediaError> {
        let gpu = Gpu::new()?;
        let device = agile_device(&gpu)?;
        let item = create_item(target)?;
        let size = item.Size().map_err(failed("taille de la source"))?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.0,
            PIXEL_FORMAT,
            POOL_BUFFERS,
            size,
        )
        .map_err(failed("Direct3D11CaptureFramePool"))?;
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(failed("CreateCaptureSession"))?;
        configure(&session, request);
        let frames = Frames::new(
            Converter::new(gpu),
            device,
            request,
            size,
            (sink, stop.clone()),
        )?;
        Self::attach(item, pool, session, frames, stop)
    }

    /// Attaches the frame and closing handlers, then starts.
    /// On failure, what was attached is removed and the session
    /// closed: nothing stays hooked to the system.
    fn attach(
        item: GraphicsCaptureItem,
        pool: Direct3D11CaptureFramePool,
        session: GraphicsCaptureSession,
        frames: Frames,
        stop: Sender<StopReason>,
    ) -> Result<Self, MediaError> {
        let on_frame =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                if let Some(pool) = pool.as_ref() {
                    frames.handle(pool);
                }
                Ok(())
            });
        let on_closed = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            let _ = stop.send(StopReason::SourceClosed);
            Ok(())
        });
        let frame_token = pool
            .FrameArrived(&on_frame)
            .map_err(failed("FrameArrived"))?;
        let closed_token = match item.Closed(&on_closed) {
            Ok(token) => token,
            Err(error) => {
                let _ = pool.RemoveFrameArrived(frame_token);
                let _ = session.Close();
                let _ = pool.Close();
                return Err(failed("Closed")(error));
            }
        };
        let capture = Self {
            item,
            pool,
            session,
            frame_token,
            closed_token,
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
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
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
