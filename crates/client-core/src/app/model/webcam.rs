//! One's own webcam (F456, F457, F471, F476): the camera seen in the launcher,
//! and the one that films for the channel. A camera only films while one of
//! them uses it (F486), and never turns on by itself: only [`WebcamIntent`]s
//! lead to an opening. The effects are executed by the engine
//! ([`WebcamCommand`]); its answers and those of the server are in
//! `webcam_events`.

use disvoice_protocol::{ClientMessage, VideoRequest};

use super::super::command::{Command, ShareCommand, ShareRequest, WebcamChoice, WebcamCommand};
use super::super::intent::WebcamIntent;
use super::super::states::ServerStates;
use super::AppModel;
use super::share::request;
use crate::i18n::{Translated, WebcamLabel};
use crate::media::CameraKey;

/// Camera seen in the launcher.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Preview {
    /// None.
    #[default]
    Off,
    /// Being opened.
    Opening(WebcamChoice),
    /// It films, for the launcher alone.
    Open(WebcamChoice),
    /// It already films for the channel: same capture, never a second one.
    Shared(WebcamChoice),
}

/// Camera that films for the channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Filming {
    /// None.
    #[default]
    Off,
    /// `start_webcam` sent: waiting for the `ack`. `started`: the server has
    /// announced a turning on since, a `webcam_stopped` may be about this one.
    Announcing { choice: WebcamChoice, started: bool },
    /// It goes out. `change`: what replaces it, asked of the engine.
    Live {
        choice: WebcamChoice,
        change: Option<WebcamChoice>,
    },
}

impl Filming {
    fn camera(&self) -> Option<&CameraKey> {
        match self {
            Self::Off => None,
            Self::Announcing { choice, .. } | Self::Live { choice, .. } => Some(&choice.camera),
        }
    }
}

/// State of one's own webcam.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct WebcamModel {
    pub(crate) preview: Preview,
    pub(crate) filming: Filming,
    /// Number of the last turning on.
    pub(super) turn: u64,
}

impl WebcamModel {
    /// Does it go out, or did it until its session was lost (F476)?
    pub(super) fn is_live(&self) -> bool {
        matches!(self.filming, Filming::Live { .. })
    }

    /// Would "Share" do something now?
    pub(crate) fn can_share(&self) -> bool {
        match (&self.preview, &self.filming) {
            (Preview::Off | Preview::Opening(_), _) => false,
            (_, Filming::Announcing { .. }) => false,
            (Preview::Open(_), Filming::Off) => true,
            (Preview::Shared(_), Filming::Off) => false,
            (Preview::Open(_) | Preview::Shared(_), Filming::Live { change, .. }) => {
                change.is_none()
            }
        }
    }

    /// Voice left or lost: nothing films any more.
    pub(super) fn forget(&mut self) {
        self.preview = Preview::Off;
        self.filming = Filming::Off;
    }
}

fn effect(command: WebcamCommand) -> Command {
    Command::Share(ShareCommand::Webcam(command))
}

impl AppModel {
    pub(super) fn webcam_intent(
        &mut self,
        action: WebcamIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            WebcamIntent::Choose { camera, definition } => {
                self.choose_camera(WebcamChoice { camera, definition }, states)
            }
            WebcamIntent::Dismiss => self.end_camera_preview(),
            WebcamIntent::Share => self.share_camera(),
            WebcamIntent::Stop => self.stop_webcam(states),
        }
    }

    /// Camera chosen in the launcher. Without a channel where it could be sent,
    /// it is not opened.
    fn choose_camera(&mut self, choice: WebcamChoice, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.voice_place(states) else {
            self.notice = Some(WebcamLabel::JoinVoice.translated());
            return Vec::new();
        };
        let allowed = states
            .state(server)
            .is_some_and(|state| state.may_film(channel));
        if !allowed {
            self.notice = Some(WebcamLabel::NotAllowed.translated());
            return self.end_camera_preview();
        }
        self.share.place = Some((server, channel));
        if self.webcam.filming.camera() == Some(&choice.camera) {
            let ended = self.end_camera_preview();
            self.webcam.preview = Preview::Shared(choice);
            return ended;
        }
        if let Preview::Opening(current) | Preview::Open(current) = &self.webcam.preview
            && *current == choice
        {
            return Vec::new();
        }
        self.webcam.preview = Preview::Opening(choice.clone());
        vec![effect(WebcamCommand::Preview(choice))]
    }

    /// The launcher no longer shows a camera: one that films for the channel
    /// goes on.
    pub(super) fn end_camera_preview(&mut self) -> Vec<Command> {
        match std::mem::take(&mut self.webcam.preview) {
            Preview::Opening(_) | Preview::Open(_) => vec![effect(WebcamCommand::EndPreview)],
            Preview::Off | Preview::Shared(_) => Vec::new(),
        }
    }

    /// "Share" on the camera chosen.
    fn share_camera(&mut self) -> Vec<Command> {
        if !self.webcam.can_share() {
            return Vec::new();
        }
        let preview = std::mem::take(&mut self.webcam.preview);
        match (preview, &mut self.webcam.filming) {
            (Preview::Open(choice), Filming::Off) => self.announce_webcam(choice),
            (Preview::Open(choice), Filming::Live { change, .. }) => {
                *change = Some(choice);
                vec![effect(WebcamCommand::Replace)]
            }
            (Preview::Shared(wanted), Filming::Live { choice, change }) if wanted != *choice => {
                let definition = wanted.definition;
                *change = Some(wanted);
                vec![effect(WebcamCommand::Retune(definition))]
            }
            // The camera that films, as it is: nothing to change.
            _ => Vec::new(),
        }
    }

    fn announce_webcam(&mut self, choice: WebcamChoice) -> Vec<Command> {
        let Some((server, _)) = self.share.place else {
            return vec![effect(WebcamCommand::EndPreview)];
        };
        self.webcam.turn += 1;
        self.webcam.filming = Filming::Announcing {
            choice,
            started: false,
        };
        let start = ClientMessage::Video(VideoRequest::StartWebcam);
        let turn = ShareRequest::StartWebcam(self.webcam.turn);
        vec![
            effect(WebcamCommand::Announce),
            request(server, start, turn),
        ]
    }

    /// The webcam goes off and its camera is released, the preview of that same
    /// camera included; the server is notified.
    pub(super) fn stop_webcam(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.release_webcam();
        if commands.is_empty() {
            return commands;
        }
        let server = self.share.place.map(|(server, _)| server);
        if let Some((server, state)) = server.and_then(|id| Some((id, states.state(id)?))) {
            let user_id = state.user_id();
            let stop = ClientMessage::Video(VideoRequest::StopWebcam { user_id });
            commands.push(request(server, stop, ShareRequest::StopWebcam));
        }
        commands
    }

    /// Same, the server already knowing it.
    pub(super) fn release_webcam(&mut self) -> Vec<Command> {
        if self.webcam.filming == Filming::Off {
            return Vec::new();
        }
        self.webcam.filming = Filming::Off;
        if let Preview::Shared(_) = self.webcam.preview {
            self.webcam.preview = Preview::Off;
        }
        vec![effect(WebcamCommand::Stop)]
    }

    /// Same as [`Self::stop_webcam`], with what is said to the user.
    pub(super) fn webcam_cut(
        &mut self,
        states: &dyn ServerStates,
        notice: Translated,
    ) -> Vec<Command> {
        let commands = self.stop_webcam(states);
        if !commands.is_empty() {
            self.notice = Some(notice);
        }
        commands
    }
}
