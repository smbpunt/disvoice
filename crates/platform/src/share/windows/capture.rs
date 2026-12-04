//! Capture d'un écran ou d'une fenêtre par Windows.Graphics.Capture
//! ([`ScreenSource`], F117, F121) : curseur visible, images au rythme
//! demandé, mises à la taille demandée (proportions gardées, jamais
//! agrandies), converties en NV12 et poussées en mémoire.
//!
//! Un fil par capture : il entre dans l'appartement COM, crée la session
//! et attend l'ordre d'arrêt. Les images arrivent sur un fil du système
//! (réserve « libre de fil ») et y sont converties. La capture s'arrête
//! quand la source est lâchée, quand la chaîne ferme sa file, quand la
//! fenêtre partagée se ferme (ou l'écran se débranche), ou quand le
//! périphérique graphique est perdu.
//!
//! Ces deux dernières fins ne peuvent pas être dites à la chaîne : ni
//! `ScreenSource` ni `FrameSink` n'ont de quoi signaler une source finie.
//! Elles sont journalisées en `warn` ; il faudrait au trait, par exemple,
//! un `FrameSink::end(raison)` ou un rappel « source terminée » pour que
//! l'interface arrête le partage (à décider avec T31).

mod frames;
mod session;

use std::sync::mpsc::{Receiver, Sender, channel};

use disvoice_client_core::media::{CaptureRequest, FrameSink, MediaError, ScreenSource};
use disvoice_protocol::ShareSource;
use windows::Graphics::Capture::GraphicsCaptureSession;

use self::session::Capture;
use super::com::{ComApartment, ComThread, Ready};
use super::picker::Target;

/// Windows.Graphics.Capture est-il là (Windows 10 1903 et plus, hors
/// éditions serveur sans bureau) ?
pub(super) fn is_supported() -> bool {
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

/// Pourquoi une capture s'arrête.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopReason {
    /// La source a été lâchée ou redémarrée.
    Dropped,
    /// La chaîne a fermé sa file.
    SinkClosed,
    /// La fenêtre partagée s'est fermée, ou l'écran a été débranché.
    SourceClosed,
    /// Le périphérique graphique a été perdu.
    DeviceLost,
}

/// Écran ou fenêtre choisi, capturé à partir de `start`.
pub(super) struct WindowsScreen {
    target: Target,
    kind: ShareSource,
    running: Option<Running>,
}

/// Fil de capture en cours.
struct Running {
    /// Ordre d'arrêt (les gestionnaires du système en gardent une copie
    /// pour arrêter aussi).
    stop: Sender<StopReason>,
    _thread: ComThread,
}

impl WindowsScreen {
    pub(super) fn new(target: Target, kind: ShareSource) -> Self {
        Self {
            target,
            kind,
            running: None,
        }
    }
}

impl ScreenSource for WindowsScreen {
    fn kind(&self) -> ShareSource {
        self.kind
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        // Une capture déjà lancée est arrêtée avant la nouvelle.
        self.running = None;
        let (stop, stopped) = channel::<StopReason>();
        let target = self.target.clone();
        let handler_stop = stop.clone();
        // Démarrage trop lent : l'appelant a abandonné, le fil le voit à
        // l'envoi de son signal et arrête aussitôt la capture.
        let thread = ComThread::spawn("capture d'écran", move |ready| {
            run(target, request, (sink, handler_stop), &stopped, ready);
        })?;
        self.running = Some(Running {
            stop,
            _thread: thread,
        });
        Ok(())
    }
}

/// Corps du fil de capture : COM, session, attente de l'arrêt, fermeture.
fn run(
    target: Target,
    request: CaptureRequest,
    (sink, handler_stop): (FrameSink, Sender<StopReason>),
    stopped: &Receiver<StopReason>,
    ready: &Ready,
) {
    // Gardée pour dire à la chaîne que la source s'est arrêtée seule.
    let ended = sink.clone();
    let started = ComApartment::multithreaded()
        .and_then(|com| Ok((com, Capture::start(&target, request, sink, handler_stop)?)));
    let (_com, capture) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        capture.stop();
        return;
    }
    // Un message, ou tous les émetteurs partis : fin.
    match stopped.recv().unwrap_or(StopReason::Dropped) {
        StopReason::SourceClosed => {
            tracing::warn!("source du partage fermée (fenêtre fermée ou écran débranché)");
            ended.end();
        }
        StopReason::DeviceLost => {
            tracing::warn!("partage arrêté : périphérique graphique perdu");
            ended.end();
        }
        StopReason::Dropped | StopReason::SinkClosed => {}
    }
    capture.stop();
}

impl Drop for Running {
    fn drop(&mut self) {
        // Ordre d'arrêt ; le champ `_thread` attend ensuite la fin du fil.
        let _ = self.stop.send(StopReason::Dropped);
    }
}
