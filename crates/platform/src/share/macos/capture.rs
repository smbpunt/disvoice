//! Capture de l'écran ou de la fenêtre choisie, par ScreenCaptureKit : NV12
//! pleine plage (`420f`) avec le curseur, mise à l'échelle par le système
//! (1080p au plus par défaut), au rythme demandé.
//!
//! Écran immobile : ScreenCaptureKit ne rend alors que des images « idle »
//! sans contenu. La dernière image est redonnée une fois par seconde, pour
//! qu'une image clé demandée par un spectateur qui arrive puisse partir
//! ([`Pacer`], logique pure).
//!
//! Arrêt : lâcher la source arrête la capture ([`Running`]), puis lâche le
//! flux. Le rappel est un objet retenu par le pont Swift de
//! `screencapturekit` tant qu'un appel est en cours : rien de ce qu'il
//! utilise n'est libéré sous lui.

use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_client_core::media::{
    CaptureRequest, Delivery, FrameSink, FrameSize, MAX_DIMENSION, MediaError, ScreenSource,
};
use disvoice_protocol::ShareSource;
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use screencapturekit::cm::SCFrameStatus;
use screencapturekit::prelude::*;
use screencapturekit::stream::delegate_trait::StreamCallbacks;

use super::{cf, pixels};

/// Délai après lequel un écran immobile redonne sa dernière image.
const IDLE_REPEAT: Duration = Duration::from_secs(1);

/// Images en attente dans ScreenCaptureKit (5 : valeur du prototype T20).
const QUEUE_DEPTH: u32 = 5;

/// `kCMTimeFlags_Valid`.
const TIME_VALID: u32 = 1;

/// Ce que l'utilisateur a choisi dans le sélecteur.
pub(crate) struct Selection {
    pub(crate) filter: SCContentFilter,
    pub(crate) kind: ShareSource,
    /// Taille de la source, en pixels.
    pub(crate) pixel_size: (u32, u32),
}

/// Flux démarré ; l'arrête quand il est lâché (bloque le temps de l'arrêt :
/// la chaîne lâche ses sources hors des tâches Tokio).
pub(crate) struct Running(SCStream);

impl Running {
    /// Crée un flux sur la sélection et le démarre ; `outputs` y branche
    /// ses rappels. Une erreur du système qui l'arrête ensuite (fenêtre
    /// fermée, autorisation retirée, « Arrêter le partage » du système) est
    /// journalisée, puis `stopped` est appelé (depuis un fil du système).
    pub(crate) fn start(
        selection: &Selection,
        config: &SCStreamConfiguration,
        name: &'static str,
        outputs: impl FnOnce(&mut SCStream) -> Result<(), SCError>,
        stopped: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, MediaError> {
        let callbacks = StreamCallbacks::new().on_error(move |error| {
            tracing::warn!("capture {name} arrêtée par le système : {error}");
            stopped();
        });
        let mut stream = SCStream::new_with_delegate(&selection.filter, config, callbacks)
            .map_err(|error| capture_error("création du flux", error))?;
        outputs(&mut stream).map_err(|error| capture_error("sortie du flux", error))?;
        stream
            .start_capture()
            .map_err(|error| capture_error("démarrage de la capture", error))?;
        Ok(Self(stream))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Err(error) = self.0.stop_capture() {
            tracing::debug!("arrêt de la capture : {error}");
        }
    }
}

/// Erreur de ScreenCaptureKit.
fn capture_error(context: &str, error: impl std::fmt::Display) -> MediaError {
    MediaError::Unavailable(format!("{context} : {error}"))
}

/// Taille des images : celle de la source ramenée dans `max_size` en gardant
/// ses proportions, sans agrandir, chaque côté arrondi au pair inférieur
/// (F121). La réduction se fait sur la taille brute : borner chaque côté
/// d'abord déformerait une source plus grande que [`MAX_DIMENSION`].
pub(crate) fn output_size(
    pixel_size: (u32, u32),
    max_size: FrameSize,
) -> Result<FrameSize, MediaError> {
    let (width, height) = (
        u64::from(pixel_size.0.max(1)),
        u64::from(pixel_size.1.max(1)),
    );
    let (max_width, max_height) = (u64::from(max_size.width()), u64::from(max_size.height()));
    let (width, height) = if width <= max_width && height <= max_height {
        (width, height)
    } else if width * max_height >= height * max_width {
        // La largeur est le côté le plus contraint.
        (max_width, height * max_width / width)
    } else {
        (width * max_height / height, max_height)
    };
    // Bornés par `max_size`, donc par `MAX_DIMENSION` : la conversion tient.
    let even = |side: u64| (u32::try_from(side).unwrap_or(MAX_DIMENSION) & !1).max(2);
    FrameSize::new(even(width), even(height))
}

/// Intervalle minimal entre deux images : 1 / (rythme + 1). Avec
/// 1 / rythme, ScreenCaptureKit rend 29,2 images par seconde pour 30 (T20).
pub(crate) fn frame_interval(frame_rate: u32) -> CMTime {
    CMTime {
        value: 1,
        timescale: i32::try_from(frame_rate.max(1)).unwrap_or(i32::MAX - 1) + 1,
        flags: TIME_VALID,
        epoch: 0,
    }
}

/// Ce que ScreenCaptureKit dit d'un échantillon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Captured {
    /// Une nouvelle image.
    New,
    /// Rien n'a changé à l'écran.
    Idle,
    /// Autre état (image en cours, suspendue, arrêt) : rien à faire.
    Other,
}

/// Que faire d'un échantillon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Lire la nouvelle image et la pousser.
    Read,
    /// Redonner la dernière image.
    Repeat,
    /// Rien.
    Skip,
}

/// Horloge et rythme d'une capture, logique pure : instants comptés depuis
/// la première image, dernière image redonnée sur un écran immobile, arrêt
/// quand la chaîne ne veut plus d'images.
#[derive(Debug, Default)]
pub(crate) struct Pacer {
    /// Instant de la première image, en nanosecondes de l'horloge du flux.
    first: Option<i128>,
    last_pushed: Option<Duration>,
    closed: bool,
}

impl Pacer {
    /// Instant d'un échantillon depuis la première image.
    pub(crate) fn elapsed(&mut self, nanos: i128) -> Duration {
        let first = *self.first.get_or_insert(nanos);
        Duration::from_nanos(u64::try_from(nanos - first).unwrap_or(0))
    }

    /// Que faire d'un échantillon arrivé à `timestamp`.
    pub(crate) fn action(&self, captured: Captured, timestamp: Duration) -> Action {
        match captured {
            _ if self.closed => Action::Skip,
            Captured::New => Action::Read,
            Captured::Idle
                if self
                    .last_pushed
                    .is_some_and(|last| timestamp >= last + IDLE_REPEAT) =>
            {
                Action::Repeat
            }
            Captured::Idle | Captured::Other => Action::Skip,
        }
    }

    /// Une image poussée à `timestamp` est devenue `delivery`.
    pub(crate) fn pushed(&mut self, timestamp: Duration, delivery: Delivery) {
        self.last_pushed = Some(timestamp);
        self.closed = delivery == Delivery::Closed;
    }
}

/// Source d'écran ScreenCaptureKit.
pub(crate) struct MacScreen {
    selection: Arc<Selection>,
    stream: Option<Running>,
}

impl MacScreen {
    pub(crate) fn new(selection: Arc<Selection>) -> Self {
        Self {
            selection,
            stream: None,
        }
    }
}

impl ScreenSource for MacScreen {
    fn kind(&self) -> ShareSource {
        self.selection.kind
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        // Un second départ arrête d'abord le premier flux.
        self.stream = None;
        let size = output_size(self.selection.pixel_size, request.max_size)?;
        let config = SCStreamConfiguration::new()
            .with_width(size.width())
            .with_height(size.height())
            .with_pixel_format(PixelFormat::YCbCr_420f)
            .with_shows_cursor(true)
            .with_queue_depth(QUEUE_DEPTH)
            .with_minimum_frame_interval(&frame_interval(request.frame_rate))
            .with_preserves_aspect_ratio(true)
            .map_err(|error| capture_error("configuration", error))?;
        // Flux arrêté par le système : le partage s'arrête et l'annonce.
        let ended = sink.clone();
        let state = Mutex::new(VideoState {
            sink,
            pacer: Pacer::default(),
            last: None,
        });
        let outputs = |stream: &mut SCStream| {
            let handler = move |sample: CMSampleBuffer, _| on_frame(&state, &sample);
            stream
                .add_output_handler(handler, SCStreamOutputType::Screen)
                .map(drop)
        };
        let running = Running::start(&self.selection, &config, "de l'image", outputs, move || {
            ended.end();
        })?;
        self.stream = Some(running);
        Ok(())
    }
}

/// Dernière image capturée, gardée retenue (pas de copie à chaque image).
struct LastImage(CFRetained<CVPixelBuffer>);

// SAFETY: un `CVPixelBuffer` est un objet CF à compteur atomique ; il n'est
// lu (verrouillé en lecture) que sous le verrou de `VideoState`.
unsafe impl Send for LastImage {}

/// État du rappel vidéo (appelé sur une file série du système, pas en
/// temps réel : le verrou n'est jamais disputé).
struct VideoState {
    sink: FrameSink,
    pacer: Pacer,
    last: Option<LastImage>,
}

fn on_frame(state: &Mutex<VideoState>, sample: &CMSampleBuffer) {
    let Ok(mut state) = state.lock() else {
        return;
    };
    let pts = sample.presentation_timestamp();
    let Some(nanos) = cf::nanos(pts.value, pts.timescale, pts.flags & TIME_VALID != 0) else {
        return;
    };
    let timestamp = state.pacer.elapsed(nanos);
    let captured = match sample.frame_status() {
        Some(SCFrameStatus::Complete) => Captured::New,
        Some(SCFrameStatus::Idle) => Captured::Idle,
        _ => Captured::Other,
    };
    match state.pacer.action(captured, timestamp) {
        Action::Read => state.last = retain_image(sample),
        Action::Repeat => {}
        Action::Skip => return,
    }
    let Some(image) = &state.last else {
        return;
    };
    match pixels::read_frame(&image.0, timestamp) {
        Ok(frame) => {
            let delivery = state.sink.push(frame);
            state.pacer.pushed(timestamp, delivery);
        }
        Err(error) => tracing::debug!("image capturée illisible : {error}"),
    }
}

/// Retient l'image d'un échantillon.
fn retain_image(sample: &CMSampleBuffer) -> Option<LastImage> {
    let image = NonNull::new(sample.image_buffer_ptr_borrowed().cast::<CVPixelBuffer>())?;
    // SAFETY: tampon prêté (+0) par l'échantillon, vivant pendant l'appel ;
    // retenu ici (+1), relâché par `CFRetained`.
    Some(LastImage(unsafe { CFRetained::retain(image) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pacer_reads_new_frames_and_repeats_an_idle_screen_once_a_second() {
        let mut pacer = Pacer::default();
        let start = pacer.elapsed(5_000_000_000);
        assert_eq!(start, Duration::ZERO);
        assert_eq!(pacer.elapsed(5_500_000_000), Duration::from_millis(500));
        // Rien à redonner avant la première image.
        assert_eq!(
            pacer.action(Captured::Idle, Duration::from_secs(9)),
            Action::Skip
        );
        assert_eq!(pacer.action(Captured::New, start), Action::Read);
        pacer.pushed(Duration::from_secs(4), Delivery::Queued);
        let soon = Duration::from_millis(4_999);
        assert_eq!(pacer.action(Captured::Idle, soon), Action::Skip);
        let later = Duration::from_secs(5);
        assert_eq!(pacer.action(Captured::Idle, later), Action::Repeat);
        assert_eq!(pacer.action(Captured::Other, later), Action::Skip);
        // Une image perdue (encodeur en retard) n'arrête rien.
        pacer.pushed(later, Delivery::Dropped);
        assert_eq!(pacer.action(Captured::New, later), Action::Read);
    }

    #[test]
    fn the_pacer_stops_once_the_share_is_closed() {
        let mut pacer = Pacer::default();
        pacer.pushed(Duration::ZERO, Delivery::Closed);
        assert_eq!(pacer.action(Captured::New, Duration::ZERO), Action::Skip);
        assert_eq!(
            pacer.action(Captured::Idle, Duration::from_secs(9)),
            Action::Skip
        );
    }

    #[test]
    fn the_source_is_scaled_down_never_up() {
        let cases = [
            // Écran 5K et Pro Display XDR : 16/9 exact, plus grands que 4096.
            ((5120, 2880), (1920, 1080)),
            ((6016, 3384), (1920, 1080)),
            // Retina de 16 pouces : la hauteur décide.
            ((3456, 2234), (1670, 1080)),
            // Fenêtres très étroites, très hautes.
            ((100, 3000), (36, 1080)),
            ((3, 3000), (2, 1080)),
            ((9000, 9000), (1080, 1080)),
            // Plus petit que la limite : gardé, ramené au pair.
            ((1281, 721), (1280, 720)),
            ((1, 1), (2, 2)),
        ];
        for (source, (width, height)) in cases {
            assert_eq!(
                output_size(source, FrameSize::FULL_HD).unwrap(),
                FrameSize::new(width, height).unwrap(),
                "source {source:?}"
            );
        }
    }

    #[test]
    fn the_interval_leaves_room_for_the_requested_rate() {
        let interval = frame_interval(30);
        assert_eq!((interval.value, interval.timescale), (1, 31));
        assert_eq!(frame_interval(0).timescale, 2);
    }
}
