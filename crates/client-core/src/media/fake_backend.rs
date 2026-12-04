//! Faux du système pour l'interface du partage (tests) : disponibilité
//! choisie, sélecteur du client ou du système, mire et codec de test, et
//! source qu'un test peut arrêter comme une fenêtre fermée.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::backend::{
    PickDone, PickError, PickedShare, ShareSupport, SourceKey, SourceOption, SourcePicker,
    VideoCodecs,
};
use super::fake::{NoShareAudio, OpenH264Decoder, OpenH264Encoder, StereoBeep, TestPattern};
use super::frame::{EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;
use super::traits::{
    CaptureRequest, FrameSink, ScreenSource, ShareAudioSource, VideoDecoder, VideoEncoder,
};

/// Comment le faux sélecteur répond.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FakePick {
    /// Mire étiquetée, avec ou sans son.
    Pattern { tag: u8, audio: bool },
    /// L'utilisateur ferme le sélecteur.
    Cancel,
}

/// Faux système de partage.
pub(crate) struct FakeShareSystem {
    support: ShareSupport,
    /// `Some` : sélecteur dessiné par le client, avec ces sources.
    sources: Option<Vec<SourceOption>>,
    pick: Mutex<FakePick>,
    /// Entrée de la dernière source démarrée, pour l'arrêter.
    last_sink: Arc<Mutex<Option<FrameSink>>>,
    /// Clés reçues par `pick`, dans l'ordre.
    picked: Mutex<Vec<Option<SourceKey>>>,
    /// Demandes de capture reçues par les sources démarrées (F121).
    requests: Arc<Mutex<Vec<CaptureRequest>>>,
    /// Les prochains décodeurs ne se créent pas.
    broken_decoder: AtomicBool,
    /// Images clés gonflées, trop lourdes pour tout plafond (F125).
    bloated: bool,
}

impl FakeShareSystem {
    /// Partage possible, sélecteur du système, mire `tag` avec son.
    pub(crate) fn new(tag: u8) -> Self {
        Self {
            support: ShareSupport::Available,
            sources: None,
            pick: Mutex::new(FakePick::Pattern { tag, audio: true }),
            last_sink: Arc::default(),
            picked: Mutex::default(),
            requests: Arc::default(),
            broken_decoder: AtomicBool::new(false),
            bloated: false,
        }
    }

    /// Encodeur aux images clés trop lourdes pour le plafond du serveur.
    pub(crate) fn with_bloated_keyframes(mut self) -> Self {
        self.bloated = true;
        self
    }

    /// Les décodeurs créés désormais échouent.
    pub(crate) fn break_decoder(&self) {
        self.broken_decoder.store(true, Ordering::Relaxed);
    }

    /// Partage impossible, pour cette raison.
    pub(crate) fn unavailable(support: ShareSupport) -> Self {
        Self {
            support,
            ..Self::new(0)
        }
    }

    /// Sélecteur dessiné par le client, avec ces sources.
    pub(crate) fn with_sources(mut self, sources: Vec<SourceOption>) -> Self {
        self.sources = Some(sources);
        self
    }

    /// Prochain choix.
    pub(crate) fn will_pick(&self, pick: FakePick) {
        *self.pick.lock().unwrap() = pick;
    }

    /// Clés reçues par `pick`.
    pub(crate) fn picked(&self) -> Vec<Option<SourceKey>> {
        self.picked.lock().unwrap().clone()
    }

    /// Demandes de capture reçues par les sources démarrées.
    pub(crate) fn capture_requests(&self) -> Vec<CaptureRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// La dernière source partagée s'arrête d'elle-même (fenêtre fermée).
    pub(crate) fn end_source(&self) {
        if let Some(sink) = self.last_sink.lock().unwrap().as_ref() {
            sink.end();
        }
    }
}

impl SourcePicker for FakeShareSystem {
    fn support(&self) -> ShareSupport {
        self.support
    }

    fn sources(&self) -> Option<Vec<SourceOption>> {
        self.sources.clone()
    }

    fn pick(&self, choice: Option<SourceKey>, done: PickDone) {
        self.picked.lock().unwrap().push(choice);
        // Comme le système : une clé hors de la liste est refusée.
        let listed = match (&self.sources, choice) {
            (Some(sources), Some(key)) => sources.iter().any(|source| source.key == key),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        let result = match self.pick.lock().unwrap().clone() {
            _ if !listed => Err(PickError::Failed("source inconnue".into())),
            FakePick::Cancel => Err(PickError::Cancelled),
            FakePick::Pattern { tag, audio } => Ok(PickedShare {
                video: Box::new(Endable {
                    pattern: TestPattern::new(FrameSize::new(640, 360).unwrap(), tag),
                    last_sink: Arc::clone(&self.last_sink),
                    requests: Arc::clone(&self.requests),
                }),
                audio: Some(if audio {
                    Box::new(StereoBeep::default()) as Box<dyn ShareAudioSource>
                } else {
                    Box::new(NoShareAudio)
                }),
            }),
        };
        // Comme le sélecteur du système : réponse depuis un autre fil.
        std::thread::spawn(move || done(result));
    }
}

impl VideoCodecs for FakeShareSystem {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        let encoder = OpenH264Encoder::default();
        if self.bloated {
            Ok(Box::new(Bloated(encoder)))
        } else {
            Ok(Box::new(encoder))
        }
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        if self.broken_decoder.load(Ordering::Relaxed) {
            return Err(MediaError::Codec("décodeur de test en panne".into()));
        }
        Ok(Box::new(OpenH264Decoder::new()?))
    }
}

/// Octets ajoutés à chaque image clé : bien plus qu'une seconde du plus
/// haut plafond.
const BLOAT: usize = 8 * 1024 * 1024;

/// Encodeur dont les images clés portent des zéros de fin (permis par
/// H.264 Annex B), pour dépasser tout plafond.
struct Bloated(OpenH264Encoder);

impl VideoEncoder for Bloated {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let Some(encoded) = self.0.encode(frame, wanted)? else {
            return Ok(None);
        };
        if !encoded.is_keyframe() {
            return Ok(Some(encoded));
        }
        let mut data = encoded.data().to_vec();
        data.resize(data.len() + BLOAT, 0);
        EncodedFrame::new(data, FrameKind::Key, encoded.timestamp()).map(Some)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.0.set_target(target)
    }
}

/// Mire dont un test garde l'entrée, pour signaler sa fin.
struct Endable {
    pattern: TestPattern,
    last_sink: Arc<Mutex<Option<FrameSink>>>,
    requests: Arc<Mutex<Vec<CaptureRequest>>>,
}

impl ScreenSource for Endable {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        *self.last_sink.lock().unwrap() = Some(sink.clone());
        self.requests.lock().unwrap().push(request);
        self.pattern.start(request, sink)
    }
}
