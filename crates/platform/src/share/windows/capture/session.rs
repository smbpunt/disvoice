//! Session Windows.Graphics.Capture : élément de capture (écran ou
//! fenêtre), réserve d'images « libre de fil », gestionnaires d'images
//! (`frames.rs`) et de fermeture branchés puis retirés.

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

/// Format des images capturées.
pub(super) const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Images dans la réserve du système.
pub(super) const POOL_BUFFERS: i32 = 2;

/// Périphérique WinRT, agile (vérifié à la construction) : utilisable
/// depuis le fil du système qui apporte les images.
pub(super) struct AgileDevice(pub(super) IDirect3DDevice);

// SAFETY: construit seulement par `agile_device`, après avoir vérifié que
// l'objet implémente `IAgileObject` (utilisable depuis n'importe quel fil,
// sans marshaling).
unsafe impl Send for AgileDevice {}
// SAFETY: idem ; un objet agile accepte les appels concurrents.
unsafe impl Sync for AgileDevice {}

/// Périphérique WinRT qui enveloppe le périphérique D3D11.
fn agile_device(gpu: &Gpu) -> Result<AgileDevice, MediaError> {
    let dxgi: IDXGIDevice = gpu.device.cast().map_err(failed("IDXGIDevice"))?;
    // SAFETY: enveloppe WinRT d'un périphérique DXGI vivant.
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
    // SAFETY: poignée d'écran retrouvée à l'ouverture, ou fenêtre vérifiée
    // à l'ouverture ; une poignée devenue invalide fait échouer l'appel,
    // sans plus.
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

/// Session de capture démarrée.
pub(super) struct Capture {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
}

impl Capture {
    /// Démarre la capture de `target` ; les images vont dans `sink`. `stop`
    /// est prévenu si la chaîne ferme sa file ou si la fenêtre se ferme.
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

    /// Branche les gestionnaires d'images et de fermeture, puis démarre.
    /// En cas d'échec, ce qui était branché est retiré et la session
    /// fermée : rien ne reste accroché au système.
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

    /// Arrête la capture : plus aucune image n'est apportée ensuite.
    pub(super) fn stop(self) {
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Réglages de la session ; certains n'existent que sur les Windows
/// récents, un refus est sans conséquence (journalisé).
fn configure(session: &GraphicsCaptureSession, request: CaptureRequest) {
    let interval = TimeSpan {
        Duration: frame_ticks(request.frame_rate),
    };
    let settings = [
        ("curseur visible", session.SetIsCursorCaptureEnabled(true)),
        ("sans bordure jaune", session.SetIsBorderRequired(false)),
        ("intervalle minimal", session.SetMinUpdateInterval(interval)),
    ];
    for (name, result) in settings {
        if let Err(error) = result {
            tracing::debug!("réglage de capture « {name} » refusé : {error}");
        }
    }
}
