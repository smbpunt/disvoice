//! Encodeur H.264 de Media Foundation ([`VideoEncoder`]) : images NV12 en
//! mémoire → Annex B, SPS et PPS devant chaque IDR, sans image B, profil
//! Constrained Baseline. Matériel d'abord, logiciel (« H264 Encoder MFT »
//! de Microsoft) sinon ; un encodeur matériel qui échoue en cours de route
//! laisse la place au logiciel, avec une image clé.
//!
//! Le MFT vit dans son propre fil COM ([`Worker`]) : chaque appel du trait y
//! envoie une copie de l'image (coût d'une copie NV12 par image, non
//! mesuré) et attend la réponse. Le MFT n'est créé qu'à la première image
//! (il lui faut la taille) et recréé seulement si la taille change, s'il
//! échoue (à l'appel suivant, avec une image clé) ou s'il ignore une
//! demande d'image clé ; le débit et la cadence changent à chaud.

mod mft;
mod session;

use std::time::Duration;

use disvoice_client_core::media::{
    EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, VideoEncoder, VideoFrame,
};

use self::session::{Pending, Session};
use super::com::Worker;
use super::h264::ParameterSets;
use super::keyframes::{KeyVerdict, KeyWatch, Outbox};
use super::mfplat::Mfplat;

#[cfg(test)]
pub(super) use self::mft::software_encoder_present;

/// Attente maximale d'une réponse de l'encodeur ouvert.
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Attente maximale quand l'encodeur doit être (r)ouvert pendant l'appel :
/// énumération et activation des MFT matériels comprises.
const OPEN_WAIT: Duration = Duration::from_secs(15);

/// Images encodées gardées en attente d'être rendues (une par appel).
const MAX_PENDING: usize = 4;

/// Débit de départ, avant le premier `set_target` de la chaîne.
const INITIAL_TARGET: EncoderTarget = EncoderTarget {
    bitrate_kbps: 4_000,
    max_bitrate_kbps: 6_000,
    frame_rate: 30,
};

/// Encodeurs essayés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EncoderChoice {
    /// Matériel d'abord, logiciel sinon.
    HardwareFirst,
    /// Logiciel seulement (tests sans carte graphique).
    SoftwareOnly,
}

enum Request {
    Encode(VideoFrame, FrameKind),
    Target(EncoderTarget),
}

type Reply = Result<Option<EncodedFrame>, MediaError>;

/// Encodeur H.264 de Media Foundation.
pub(super) struct MfEncoder {
    worker: Worker<Request, Reply>,
    /// Taille de la dernière image encodée sans erreur : une autre taille,
    /// ou une erreur, rouvre l'encodeur (attente [`OPEN_WAIT`]).
    open_size: Option<FrameSize>,
}

impl MfEncoder {
    /// Démarre le fil de l'encodeur (COM et Media Foundation) ; le MFT
    /// est choisi à la première image.
    pub(super) fn new(choice: EncoderChoice) -> Result<Self, MediaError> {
        let worker = Worker::spawn(
            "encodeur H.264",
            move |api| Ok(EncoderState::new(api, choice)),
            |state: &mut EncoderState, request| match request {
                Request::Encode(frame, wanted) => state.encode(&frame, wanted),
                Request::Target(target) => state.set_target(target).map(|()| None),
            },
        )?;
        Ok(Self {
            worker,
            open_size: None,
        })
    }
}

impl VideoEncoder for MfEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let wait = if self.open_size == Some(frame.size()) {
            CALL_WAIT
        } else {
            OPEN_WAIT
        };
        let reply = self
            .worker
            .call(Request::Encode(frame.clone(), wanted), wait)
            .and_then(|reply| reply);
        self.open_size = reply.is_ok().then_some(frame.size());
        reply
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.worker
            .call(Request::Target(target), CALL_WAIT)?
            .map(drop)
    }
}

/// État du fil de l'encodeur.
struct EncoderState {
    api: Mfplat,
    choice: EncoderChoice,
    target: EncoderTarget,
    session: Option<Session>,
    params: ParameterSets,
    pending: Pending,
    watch: KeyWatch,
}

impl EncoderState {
    fn new(api: Mfplat, choice: EncoderChoice) -> Self {
        Self {
            api,
            choice,
            target: INITIAL_TARGET,
            session: None,
            params: ParameterSets::default(),
            pending: Outbox::new(MAX_PENDING),
            watch: KeyWatch::default(),
        }
    }

    /// Session prête pour cette taille ; `true` si elle vient d'être
    /// ouverte (première image : image clé).
    fn ready_session(&mut self, frame: &VideoFrame) -> Result<bool, MediaError> {
        let usable = self
            .session
            .as_ref()
            .is_some_and(|session| session.size() == frame.size());
        if usable {
            return Ok(false);
        }
        self.session = None;
        self.params = ParameterSets::default();
        self.pending.clear();
        // Type négocié à la cadence demandée à l'ouverture ; les cadences
        // suivantes passent par la correction du débit ([`Rates`]).
        let session = Session::open(self.api, self.choice, frame.size(), self.target)?;
        tracing::info!(
            encoder = session.name(),
            hardware = session.is_hardware(),
            "encodeur H.264 ouvert"
        );
        self.session = Some(session);
        Ok(true)
    }

    fn encode(&mut self, frame: &VideoFrame, wanted: FrameKind) -> Reply {
        let opened = self.ready_session(frame)?;
        let key = opened || wanted == FrameKind::Key || self.pending.take_key_request();
        if key {
            self.watch.requested();
        }
        let keys_before = self.pending.keys();
        let result = match self.session.as_mut() {
            Some(session) => session.encode(frame, key, &mut self.params, &mut self.pending),
            None => Err(MediaError::Codec("encodeur absent".into())),
        };
        if let Err(error) = result {
            return self.recover(frame, error);
        }
        if self.pending.keys() > keys_before {
            self.watch.key_seen();
        }
        if self.watch.frame_given() == KeyVerdict::Overdue {
            // L'encodeur ignore la demande : rouvert à l'image suivante, ce
            // qui donne une IDR.
            tracing::warn!("image clé demandée jamais rendue : encodeur rouvert");
            self.session = None;
        }
        Ok(self.pending.pop())
    }

    /// Après une erreur : l'encodeur est fermé (rouvert à l'appel suivant,
    /// avec une image clé) ; un encodeur matériel laisse sa place au
    /// logiciel, essayé aussitôt.
    fn recover(&mut self, frame: &VideoFrame, error: MediaError) -> Reply {
        let hardware = self.session.as_ref().is_some_and(Session::is_hardware);
        self.session = None;
        if !hardware || self.choice == EncoderChoice::SoftwareOnly {
            return Err(error);
        }
        tracing::warn!("encodeur matériel en échec ({error}) : encodeur logiciel");
        self.choice = EncoderChoice::SoftwareOnly;
        self.encode(frame, FrameKind::Key)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.target = target;
        if let Some(session) = self.session.as_mut() {
            session.retarget(target);
        }
        Ok(())
    }
}
