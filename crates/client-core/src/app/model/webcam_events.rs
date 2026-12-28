//! One's own webcam: answers of the server (`ack`, refusal, `webcam_started`,
//! `webcam_stopped`) and of the engine that holds the cameras.

use disvoice_protocol::{ErrorCode, ShareStopReason, UserId};

use super::super::command::{Command, ShareCommand, WebcamCommand};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::launcher::{CameraTrouble, Problem};
use super::webcam::{Filming, Preview};
use crate::i18n::{ConnectionText, Lang, Translated, WebcamLabel, WebcamText};
use crate::media::{CameraAccess, SendState};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Response of the engine about the cameras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WebcamEvent {
    /// The camera of the launcher films, or could not be opened.
    PreviewOpened(Result<(), CameraTrouble>),
    /// The camera of the launcher went away.
    PreviewEnded,
    /// The camera could not be linked to the session.
    BeginFailed(Translated),
    /// The change asked for is made.
    Changed,
    /// It could not be: the previous camera or setting goes on (F456).
    ChangeRefused(Translated),
    /// New send state of the webcam.
    SendState(SendState),
    /// The camera that films for the channel went away.
    CameraEnded,
    /// Same, while its setting was changing.
    CameraLost(Translated),
}

/// Refusal of `start_webcam`, in plain words (F469, F470).
fn start_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::WebcamLimitReached) => WebcamLabel::LimitReached,
        RequestError::Rejected(ErrorCode::Forbidden) => WebcamLabel::Forbidden,
        RequestError::Rejected(ErrorCode::InvalidState) => WebcamLabel::JoinFirst,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

fn with_reason(text: fn(String) -> WebcamText, reason: &Translated) -> Translated {
    Translated::new(|lang| text(reason.text(lang).to_owned()).text(lang))
}

impl AppModel {
    /// `ack` of `start_webcam`: only now does the camera reach the session.
    pub(super) fn webcam_acked(&mut self, server: ServerId, turn: u64) -> Vec<Command> {
        match std::mem::take(&mut self.webcam.filming) {
            Filming::Announcing { choice, .. } if turn == self.webcam.turn => {
                self.webcam.filming = Filming::Live {
                    choice,
                    change: None,
                };
                let begin = WebcamCommand::Begin(server);
                vec![Command::Share(ShareCommand::Webcam(begin))]
            }
            other => {
                self.webcam.filming = other;
                Vec::new()
            }
        }
    }

    /// Refusal of `start_webcam`: the camera is released. Nothing is said of it
    /// when the server itself is lost (F561).
    pub(super) fn webcam_refused(&mut self, turn: u64, error: &RequestError) -> Vec<Command> {
        let announcing = matches!(self.webcam.filming, Filming::Announcing { .. });
        if !announcing || turn != self.webcam.turn {
            return Vec::new();
        }
        if let RequestError::NotConnected | RequestError::Interrupted = error {
            return self.release_webcam();
        }
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            WebcamText::Refused(start_refusal(error, zone, lang)).text(lang)
        }));
        self.release_webcam()
    }

    /// Failure of `stop_webcam`, mine or that of another: it may still be on.
    pub(super) fn webcam_stop_failed(&mut self, error: &RequestError) {
        let zone = self.zone;
        let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
        self.notice = Some(Translated::new(|lang| {
            WebcamText::StopFailed(reason(lang)).text(lang)
        }));
    }

    /// `webcam_started`: mine is now known of the server.
    pub(super) fn webcam_started(
        &mut self,
        server: ServerId,
        user: UserId,
        states: &dyn ServerStates,
    ) {
        let mine = self.is_my_webcam(server, user, states);
        if let (true, Filming::Announcing { started, .. }) = (mine, &mut self.webcam.filming) {
            *started = true;
        }
    }

    /// `webcam_stopped`: mine is released, whoever turned it off.
    pub(super) fn webcam_stopped(
        &mut self,
        server: ServerId,
        user: UserId,
        reason: ShareStopReason,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !self.is_my_webcam(server, user, states) {
            return Vec::new();
        }
        let commands = match (&self.webcam.filming, reason) {
            // Turned off then on again: only the previous one can have been
            // turned off by its owner, or before this one was announced.
            (Filming::Announcing { started: false, .. }, _)
            | (Filming::Announcing { .. }, ShareStopReason::Stopped) => return Vec::new(),
            // Perhaps the previous one still: the server is told, so as not to
            // keep on a webcam that has no camera any more.
            (Filming::Announcing { .. }, _) => self.stop_webcam(states),
            (Filming::Off | Filming::Live { .. }, _) => self.release_webcam(),
        };
        if !commands.is_empty() {
            match reason {
                ShareStopReason::StoppedByAdmin => {
                    self.notice = Some(WebcamLabel::StoppedByAdmin.translated());
                }
                ShareStopReason::NotAllowed => {
                    self.notice = Some(WebcamLabel::NoLongerAllowed.translated());
                }
                ShareStopReason::Stopped
                | ShareStopReason::SourceClosed
                | ShareStopReason::LeftVoice => {}
            }
        }
        commands
    }

    fn is_my_webcam(&self, server: ServerId, user: UserId, states: &dyn ServerStates) -> bool {
        let here = self.share.place.map(|(at, _)| at) == Some(server);
        let me = states.state(server).map(ServerState::user_id);
        here && me == Some(user)
    }

    /// Response of the engine.
    pub(super) fn webcam_event(
        &mut self,
        event: WebcamEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match event {
            WebcamEvent::PreviewOpened(result) => self.camera_opened(result),
            WebcamEvent::PreviewEnded => {
                self.camera_trouble(CameraTrouble::Lost);
                self.end_camera_preview()
            }
            WebcamEvent::BeginFailed(reason) | WebcamEvent::CameraLost(reason) => {
                self.webcam_cut(states, with_reason(WebcamText::Interrupted, &reason))
            }
            WebcamEvent::CameraEnded => {
                self.webcam_cut(states, WebcamLabel::CameraGone.translated())
            }
            WebcamEvent::SendState(state) => {
                self.webcam.too_large = state == SendState::TooLargeForCap;
                Vec::new()
            }
            WebcamEvent::Changed => {
                if let Filming::Live { choice, change } = &mut self.webcam.filming
                    && let Some(made) = change.take()
                {
                    *choice = made;
                }
                Vec::new()
            }
            WebcamEvent::ChangeRefused(reason) => {
                if let Filming::Live { change, .. } = &mut self.webcam.filming {
                    *change = None;
                }
                self.notice = Some(with_reason(WebcamText::ChangeRefused, &reason));
                Vec::new()
            }
        }
    }

    fn camera_opened(&mut self, result: Result<(), CameraTrouble>) -> Vec<Command> {
        let Preview::Opening(choice) = &self.webcam.preview else {
            return Vec::new();
        };
        match result {
            Ok(()) => self.webcam.preview = Preview::Open(choice.clone()),
            Err(trouble) => {
                self.webcam.preview = Preview::Off;
                self.camera_trouble(trouble);
            }
        }
        // The system may have just asked for the access.
        match self.launcher.as_ref().map(|open| open.cameras.access) {
            Some(CameraAccess::NotAsked | CameraAccess::Denied) => self.read_cameras_again(),
            Some(CameraAccess::Granted) | None => Vec::new(),
        }
    }

    /// Said in the launcher, where the camera was chosen (F449).
    fn camera_trouble(&mut self, trouble: CameraTrouble) {
        if let Some(launcher) = &mut self.launcher {
            launcher.problem = Some(Problem::Camera(trouble));
        }
    }
}
