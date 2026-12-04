//! Traitement de chaque image capturée, sur le fil du système qui
//! l'apporte : rythme, taille stable, conversion NV12, envoi à la chaîne.
//!
//! Une erreur sur une image est journalisée en `warn` la première fois,
//! en `debug` ensuite ; un périphérique graphique perdu arrête la capture.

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

/// Ce que le gestionnaire d'images garde entre deux images.
pub(super) struct Frames {
    state: Mutex<FrameState>,
    device: AgileDevice,
    sink: FrameSink,
    max_size: FrameSize,
    stop: Sender<StopReason>,
    /// Une erreur a déjà été journalisée en `warn`.
    warned: AtomicBool,
}

struct FrameState {
    converter: Converter,
    pacer: FramePacer,
    /// Taille suivie une fois stable.
    size: StableSize,
    /// Taille courante des textures de la réserve (la taille adoptée).
    pool_size: (u32, u32),
    /// Instant de la première image (horloge du système, 100 ns).
    origin: Option<i64>,
}

impl Frames {
    /// Prépare la conversion pour la taille de départ de la source : une
    /// erreur (processeur vidéo absent…) remonte ici, donc à `start`.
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

    /// Rappel du système : traite l'image, journalise un échec.
    pub(super) fn handle(&self, pool: &Direct3D11CaptureFramePool) {
        let Err(error) = self.on_frame(pool) else {
            return;
        };
        let lost = self
            .state
            .lock()
            .map_or(true, |state| state.converter.device_lost());
        if lost {
            tracing::warn!("périphérique graphique perdu ({error}) : capture arrêtée");
            let _ = self.stop.send(StopReason::DeviceLost);
        } else if !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!("image capturée perdue : {error} (les suivantes en debug)");
        } else {
            tracing::debug!("image capturée perdue : {error}");
        }
    }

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
        let origin = *state.origin.get_or_insert(time);
        let at = from_ticks(time - origin);
        let adopted = state
            .size
            .observe(even_size(content.Width, content.Height), at);
        if adopted != state.pool_size {
            // Nouvelle taille stable : réserve à cette taille, pour les
            // images suivantes.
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
