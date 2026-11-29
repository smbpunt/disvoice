//! Windows.Graphics.Capture pour les exemples T21 (jetable) : élément de
//! capture créé depuis une fenêtre ou un écran choisi dans notre liste,
//! réserve d'images « libre de fil » (rappel sur un fil du système), curseur
//! visible.

#![allow(dead_code)]

use std::sync::Mutex;

use anyhow::Context as _;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{IInspectable, Interface as _};

use crate::d3d::Gpu;
use crate::measure::SendCom;

#[derive(Clone, Copy, Debug)]
pub enum Target {
    Monitor(HMONITOR),
    Window(HWND),
}

/// Image arrivée, telle que la rend le système.
pub struct Arrived {
    /// Texture BGRA de la réserve (à copier avant de rendre la main).
    pub texture: ID3D11Texture2D,
    /// Taille utile (le contenu peut être plus petit que la texture
    /// pendant un redimensionnement).
    pub width: u32,
    pub height: u32,
    /// Horodatage du système (QPC en ns, même origine que `host_ns`).
    pub captured_ns: u64,
}

/// Réglages de la session et leur résultat (certains n'existent que sur
/// les versions récentes de Windows 11).
#[derive(Clone, Debug, Default)]
pub struct Applied {
    pub notes: Vec<String>,
}

pub fn supported() -> bool {
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

pub fn create_item(target: Target) -> anyhow::Result<GraphicsCaptureItem> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .context("fabrique GraphicsCaptureItem")?;
    // SAFETY: fenêtre ou écran tiré de la liste construite juste avant.
    unsafe {
        match target {
            Target::Monitor(h) => interop.CreateForMonitor(h).context("CreateForMonitor"),
            Target::Window(h) => interop.CreateForWindow(h).context("CreateForWindow"),
        }
    }
}

fn winrt_device(gpu: &Gpu) -> anyhow::Result<IDirect3DDevice> {
    let dxgi: IDXGIDevice = gpu.device.cast()?;
    // SAFETY: enveloppe WinRT d'un périphérique DXGI vivant.
    let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
        .context("CreateDirect3D11DeviceFromDXGIDevice")?;
    Ok(inspectable.cast()?)
}

pub struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    token: i64,
    pub item_size: (i32, i32),
}

/// État du rappel : taille courante de la réserve, pour la recréer si le
/// contenu change de taille.
struct PoolState {
    size: SizeInt32,
    recreated: u64,
}

impl Capture {
    /// Démarre la capture ; `on_frame` est appelé sur un fil du système
    /// pour chaque image (une à la fois).
    pub fn start(
        gpu: &Gpu,
        item: &GraphicsCaptureItem,
        min_interval_100ns: Option<i64>,
        on_frame: impl Fn(Arrived) + Send + 'static,
        on_error: impl Fn(String) + Send + 'static,
        on_recreate: impl Fn(u32, u32) + Send + 'static,
    ) -> anyhow::Result<(Self, Applied)> {
        let device = winrt_device(gpu)?;
        let size = item.Size()?;
        let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, 2, size)
            .context("Direct3D11CaptureFramePool::CreateFreeThreaded")?;
        let session = pool
            .CreateCaptureSession(item)
            .context("CreateCaptureSession")?;
        let mut applied = Applied::default();
        let mut note = |what: &str, r: windows::core::Result<()>| {
            applied.notes.push(match r {
                Ok(()) => format!("{what} : ok"),
                Err(e) => format!("{what} : indisponible ({:#010x})", e.code().0),
            });
        };
        note("curseur visible", session.SetIsCursorCaptureEnabled(true));
        note("sans bordure jaune", session.SetIsBorderRequired(false));
        if let Some(interval) = min_interval_100ns {
            note(
                "intervalle minimal (MinUpdateInterval)",
                session.SetMinUpdateInterval(TimeSpan { Duration: interval }),
            );
        }
        note(
            "fenêtres secondaires (menus)",
            session.SetIncludeSecondaryWindows(true),
        );

        // SAFETY: l'enveloppe WinRT du périphérique est agile ;
        // elle ne sert qu'à recréer la réserve depuis le rappel.
        let device = unsafe { SendCom::new(device) };
        let state = Mutex::new(PoolState { size, recreated: 0 });
        let handler =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                let Some(pool) = pool.as_ref() else {
                    return Ok(());
                };
                let frame = match pool.TryGetNextFrame() {
                    Ok(f) => f,
                    Err(e) => {
                        on_error(format!("TryGetNextFrame : {e}"));
                        return Ok(());
                    }
                };
                let content = frame.ContentSize()?;
                if let Ok(mut s) = state.lock()
                    && (content.Width != s.size.Width || content.Height != s.size.Height)
                    && content.Width > 0
                    && content.Height > 0
                {
                    s.size = content;
                    s.recreated += 1;
                    if let Err(e) = pool.Recreate(device.get(), format, 2, content) {
                        on_error(format!("Recreate : {e}"));
                    }
                    on_recreate(content.Width as u32, content.Height as u32);
                }
                let time = frame.SystemRelativeTime()?;
                let surface = frame.Surface()?;
                let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
                // SAFETY: interface DXGI de la surface d'une image vivante.
                let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
                let (tw, th) = crate::d3d::texture_size(&texture);
                on_frame(Arrived {
                    texture,
                    width: (content.Width.max(2) as u32).min(tw) & !1,
                    height: (content.Height.max(2) as u32).min(th) & !1,
                    captured_ns: (time.Duration.max(0) as u64) * 100,
                });
                // L'image retourne à la réserve quand `frame` est libérée.
                drop(frame);
                Ok(())
            });
        let token = pool.FrameArrived(&handler).context("FrameArrived")?;
        session.StartCapture().context("StartCapture")?;
        Ok((
            Self {
                session,
                pool,
                token,
                item_size: (size.Width, size.Height),
            },
            applied,
        ))
    }

    pub fn stop(self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
