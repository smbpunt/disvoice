//! Changes of the share in progress (F456, F458): "Change the source or the
//! quality" opens the launcher on what is shared, and "Share" replaces it
//! there, without stopping it. The old source goes on until the engine has the
//! new one in its place, and goes on for good if it cannot.

use disvoice_protocol::{ClientMessage, ErrorCode, VideoRequest};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::intent::LauncherTab;
use super::super::states::ServerStates;
use super::super::video_prefs::ShareSound;
use super::AppModel;
use super::launcher::{Capture, Chosen, Opened, Step};
use super::share::{Outgoing, SentSound, SharedSource, request};
use super::share_events::start_refusal;
use super::webcam::Filming;
use crate::i18n::{ShareLabel, ShareText, Translated};
use crate::servers::{RequestError, ServerId};

fn update(shared: &SharedSource) -> ClientMessage {
    ClientMessage::Video(VideoRequest::UpdateShare {
        source: shared.source,
        audio: shared.sound.audio(),
    })
}

fn refused(reason: &Translated) -> Translated {
    Translated::new(|lang| ShareText::ChangeRefused(reason.text(lang).to_owned()).text(lang))
}

impl AppModel {
    /// Tab of what "Change" changes: the screen or the window, before the
    /// webcam (F458). `None`: nothing goes out yet that could be changed.
    pub(crate) fn change_tab(&self, states: &dyn ServerStates) -> Option<LauncherTab> {
        let shared = self.share.outgoing.live();
        let shared = shared.map(|shared| LauncherTab::of(shared.source));
        let filming = matches!(self.webcam.filming, Filming::Live { .. });
        let tabs = [shared, filming.then_some(LauncherTab::Cameras)];
        let mut tabs = tabs.into_iter().flatten();
        tabs.find(|tab| self.tab_block(*tab, states).is_none())
    }

    /// "Change the source or the quality": the launcher, at the settings of
    /// what is shared.
    pub(super) fn change_shared(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let tab = self.change_tab(states);
        let Some(tab) = tab.filter(|_| self.launcher.is_none()) else {
            return Vec::new();
        };
        let commands = self.open_launcher(tab, states);
        if let Some(launcher) = &mut self.launcher {
            launcher.step = Step::Settings;
        }
        commands
    }

    /// The settings of what is shared, as long as it is the one shown: those
    /// chosen since and given up are not taken for its own. What this server
    /// allows less of is not forgotten (F454).
    pub(super) fn keep_shared_settings(&mut self) {
        let shown = self.launcher.as_ref();
        let shown = shown.and_then(|launcher| launcher.chosen.as_ref());
        let as_it_is = shown.is_some_and(|chosen| chosen.capture == Capture::Shared);
        let Some(shared) = self.share.outgoing.live().filter(|_| as_it_is) else {
            return;
        };
        let prefs = &mut self.interface.video;
        prefs.set_quality(shared.wanted);
        match shared.sound {
            SentSound::Sent => prefs.sound = ShareSound::On,
            SentSound::LeftOut => prefs.sound = ShareSound::Off,
            SentSound::NotCaptured => {}
        }
    }

    /// Would "Share" do something of the screen or window chosen now? Not
    /// while a previous change is under way.
    pub(crate) fn can_share_source(&self) -> bool {
        let ready = self
            .launcher
            .as_ref()
            .is_some_and(|open| open.ready().is_some());
        ready && !self.share.outgoing.is_changing()
    }

    /// "Share" while a share is in progress: the server is told, then the new
    /// source replaces the old one. The share as it is: nothing to change.
    pub(super) fn share_change(
        &mut self,
        server: ServerId,
        wanted: SharedSource,
        capture: Capture,
    ) -> Vec<Command> {
        let Outgoing::Live { change, .. } = &mut self.share.outgoing else {
            return Vec::new();
        };
        if capture == Capture::Shared {
            return Vec::new();
        }
        let audio = wanted.sound.audio();
        let message = update(&wanted);
        *change = Some(wanted);
        vec![
            Command::Share(ShareCommand::Announce(audio)),
            request(server, message, ShareRequest::Update),
        ]
    }

    /// Refusal of `update_share`: the new source is released.
    pub(super) fn change_not_announced(&mut self, error: &RequestError) -> Vec<Command> {
        if self.take_change().is_none() {
            return Vec::new();
        }
        let zone = self.zone;
        self.notice = Some(refused(&Translated::new(|lang| match error {
            RequestError::Rejected(ErrorCode::NotFound) => ShareLabel::Ended.text(lang).to_owned(),
            other => start_refusal(other, zone, lang),
        })));
        vec![Command::Share(ShareCommand::KeepCurrent)]
    }

    /// The engine has put the new source in the place of the old one.
    pub(super) fn source_changed(&mut self) -> Vec<Command> {
        let Some(made) = self.take_change() else {
            return Vec::new();
        };
        if let Outgoing::Live { shared, .. } = &mut self.share.outgoing {
            *shared = made;
        }
        let commands = self.show_what_is_shared();
        self.keep_shared_settings();
        commands
    }

    /// It could not: the old one goes on, and the server is told of it again.
    pub(super) fn source_not_changed(&mut self, reason: &Translated) -> Vec<Command> {
        if self.take_change().is_none() {
            return Vec::new();
        }
        self.notice = Some(refused(reason));
        let place = self.share.place;
        let back = place.zip(self.share.outgoing.live());
        let back = back
            .map(|((server, _), shared)| request(server, update(shared), ShareRequest::UpdateBack));
        back.into_iter().collect()
    }

    fn take_change(&mut self) -> Option<SharedSource> {
        match &mut self.share.outgoing {
            Outgoing::Idle | Outgoing::Announcing(_) => None,
            Outgoing::Live { change, .. } => change.take(),
        }
    }

    /// A launcher opened meanwhile on the source that is no longer shared
    /// shows the one that is now, if it is of the kind of its tab.
    fn show_what_is_shared(&mut self) -> Vec<Command> {
        let shared = self.share.outgoing.live();
        let (Some(launcher), Some(shared)) = (&mut self.launcher, shared) else {
            return Vec::new();
        };
        let shown = launcher.chosen.as_ref().map(|chosen| chosen.capture);
        let Some(capture) = shown.filter(|capture| *capture != Capture::Own) else {
            return Vec::new();
        };
        let same_kind = launcher.tab.source() == Some(shared.source);
        launcher.chosen = same_kind.then(|| Chosen::shared(shared));
        // A second capture, open or not yet, was that of the old one. Another
        // source being opened stays wanted.
        let opening = launcher.opening.as_ref().map(|opening| &opening.what);
        let command = match (capture, opening) {
            (_, Some(Opened::Same)) | (Capture::SharedAgain, None) => {
                launcher.opening = None;
                ShareCommand::Discard
            }
            (Capture::SharedAgain, Some(_)) => ShareCommand::DropPreview,
            (Capture::Own | Capture::Shared, _) => return Vec::new(),
        };
        vec![Command::Share(command)]
    }
}
