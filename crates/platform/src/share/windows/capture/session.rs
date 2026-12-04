//! Session Windows.Graphics.Capture : élément de capture (écran ou
//! fenêtre), réserve d'images « libre de fil », et traitement de chaque
//! image sur le fil du système qui l'apporte.

use std::sync::Mutex;
use std::sync::mpsc::Sender;

use disvoice_client_core::media::{CaptureRequest, Delivery, FrameSink, FrameSize, MediaError};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Com::IAgileObject;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{IInspectable, Interface as _};

use super::super::com::failed;
use super::super::gpu::{Converter, Gpu};
use super::super::mf::{frame_ticks, from_ticks};
use super::super::pacing::FramePacer;
use super::super::picker::Target;
use super::super::sizing::output_size;

/// Format des images capturées.
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Images dans la réserve du système.
const POOL_BUFFERS: i32 = 2;

/// Périphérique WinRT, agile (vérifié à la construction) : utilisable
/// depuis le fil du système qui apporte les images.
struct AgileDevice(IDirect3DDevice);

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
        stop: Sender<()>,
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
        let frames = Frames {
            state: Mutex::new(FrameState {
                converter: Converter::new(gpu),
                pacer: FramePacer::new(request.frame_rate),
                pool_size: size,
                origin: None,
            }),
            device,
            sink,
            max_size: request.max_size,
            stop: stop.clone(),
        };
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
        stop: Sender<()>,
    ) -> Result<Self, MediaError> {
        let on_frame =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                if let Some(pool) = pool.as_ref()
                    && let Err(error) = frames.on_frame(pool)
                {
                    tracing::debug!("image capturée perdue : {error}");
                }
                Ok(())
            });
        let on_closed = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            let _ = stop.send(());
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

/// Ce que le gestionnaire d'images garde entre deux images.
struct Frames {
    state: Mutex<FrameState>,
    device: AgileDevice,
    sink: FrameSink,
    max_size: FrameSize,
    stop: Sender<()>,
}

struct FrameState {
    converter: Converter,
    pacer: FramePacer,
    /// Taille courante des textures de la réserve.
    pool_size: SizeInt32,
    /// Instant de la première image (horloge du système, 100 ns).
    origin: Option<i64>,
}

impl Frames {
    /// Traite une image apportée par le système.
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
            // Fenêtre réduite : rien à montrer.
            return Ok(());
        }
        if content != state.pool_size {
            // Source redimensionnée : réserve à la nouvelle taille, pour
            // les images suivantes.
            pool.Recreate(&self.device.0, PIXEL_FORMAT, POOL_BUFFERS, content)
                .map_err(failed("Recreate"))?;
            state.pool_size = content;
        }
        let origin = *state.origin.get_or_insert(time);
        let at = from_ticks(time - origin);
        if !state.pacer.admit(at) {
            return Ok(());
        }
        let (texture, desc) = frame_texture(&frame)?;
        let even = |content: i32, texture: u32| (content.unsigned_abs().min(texture) & !1).max(2);
        let input = (
            even(content.Width, desc.Width),
            even(content.Height, desc.Height),
        );
        let output = output_size(input.0, input.1, self.max_size)?;
        let video = state.converter.convert(&texture, input, output, at)?;
        drop(state);
        drop(frame);
        if self.sink.push(video) == Delivery::Closed {
            let _ = self.stop.send(());
        }
        Ok(())
    }
}

/// Texture D3D11 d'une image capturée, et son descripteur. Elle appartient
/// à la réserve : valable tant que `frame` n'est pas lâchée.
fn frame_texture(
    frame: &Direct3D11CaptureFrame,
) -> Result<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC), MediaError> {
    let access: IDirect3DDxgiInterfaceAccess = frame
        .Surface()
        .and_then(|surface| surface.cast())
        .map_err(failed("surface de l'image"))?;
    // SAFETY: interface DXGI de la surface d'une image vivante.
    let texture: ID3D11Texture2D =
        unsafe { access.GetInterface() }.map_err(failed("texture de l'image"))?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: remplit le descripteur d'une texture vivante.
    unsafe { texture.GetDesc(&mut desc) };
    Ok((texture, desc))
}
