//! Encodeur H.264 de Media Foundation ([`VideoEncoder`]) : images NV12 en
//! mémoire → Annex B, SPS et PPS devant chaque IDR, sans image B, profil
//! Constrained Baseline. Matériel d'abord, logiciel (« H264 Encoder MFT »
//! de Microsoft) sinon ; un encodeur matériel qui échoue en cours de route
//! laisse la place au logiciel, avec une image clé.
//!
//! Le MFT vit dans son propre fil COM ([`Worker`]) : chaque appel du trait y
//! envoie une copie de l'image (coût d'une copie NV12 par image, non
//! mesuré) et attend la réponse. Le MFT n'est créé qu'à la première image
//! (il lui faut la taille) et recréé seulement si la taille change ; le
//! débit et la cadence changent à chaud.

mod mft;
mod session;

use std::collections::VecDeque;
use std::time::Duration;

use disvoice_client_core::media::{
    EncodedFrame, EncoderTarget, FrameKind, MediaError, VideoEncoder, VideoFrame,
};

use self::session::Session;
use super::com::Worker;
use super::h264::ParameterSets;

#[cfg(test)]
pub(super) use self::mft::software_encoder_present;

/// Attente maximale d'une réponse de l'encodeur (création comprise).
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Images encodées gardées en attente d'être rendues (une par appel) :
/// au-delà, la plus ancienne est perdue.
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
}

impl MfEncoder {
    /// Démarre le fil de l'encodeur (COM et Media Foundation) ; le MFT
    /// est choisi à la première image.
    pub(super) fn new(choice: EncoderChoice) -> Result<Self, MediaError> {
        let worker = Worker::spawn(
            "encodeur H.264",
            move || Ok(EncoderState::new(choice)),
            |state: &mut EncoderState, request| match request {
                Request::Encode(frame, wanted) => state.encode(&frame, wanted),
                Request::Target(target) => state.set_target(target).map(|()| None),
            },
        )?;
        Ok(Self { worker })
    }
}

impl VideoEncoder for MfEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        self.worker
            .call(Request::Encode(frame.clone(), wanted), CALL_WAIT)?
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.worker
            .call(Request::Target(target), CALL_WAIT)?
            .map(drop)
    }
}

/// État du fil de l'encodeur.
struct EncoderState {
    choice: EncoderChoice,
    target: EncoderTarget,
    session: Option<Session>,
    params: ParameterSets,
    pending: VecDeque<EncodedFrame>,
}

impl EncoderState {
    fn new(choice: EncoderChoice) -> Self {
        Self {
            choice,
            target: INITIAL_TARGET,
            session: None,
            params: ParameterSets::default(),
            pending: VecDeque::new(),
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
        // Type négocié à la cadence la plus haute (F121 : 30 images/s), la
        // cadence courante suit ensuite à chaud.
        let nominal = EncoderTarget {
            frame_rate: INITIAL_TARGET.frame_rate,
            ..self.target
        };
        let mut session = Session::open(self.choice, frame.size(), nominal)?;
        session.retarget(self.target);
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
        let key = opened || wanted == FrameKind::Key;
        let result = match self.session.as_mut() {
            Some(session) => session.encode(frame, key, &mut self.params, &mut self.pending),
            None => Err(MediaError::Codec("encodeur absent".into())),
        };
        if let Err(error) = result {
            let hardware = self.session.as_ref().is_some_and(Session::is_hardware);
            self.session = None;
            if !hardware || self.choice == EncoderChoice::SoftwareOnly {
                return Err(error);
            }
            // Repli définitif sur le logiciel, à partir d'une image clé.
            tracing::warn!("encodeur matériel en échec ({error}) : encodeur logiciel");
            self.choice = EncoderChoice::SoftwareOnly;
            return self.encode(frame, FrameKind::Key);
        }
        while self.pending.len() > MAX_PENDING {
            self.pending.pop_front();
        }
        Ok(self.pending.pop_front())
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.target = target;
        if let Some(session) = self.session.as_mut() {
            session.retarget(target);
        }
        Ok(())
    }
}
