//! A share changed while it goes on, end to end, against a real server
//! (F456, F458): nothing of the new source before "Share" (F486), nothing of
//! the old one after, the picker of the system opened once, and my own image in
//! the call (F459).

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, ShareAudio, ShareSource, VideoRequest};

use super::super::share::share_shown;
use super::super::share_faults::until;
use super::launcher::windows;
use super::stage::{QUIET, Stage};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, VideoIntent};
use crate::app::view::LauncherBodyView;
use crate::media::fake_pickers::FakeMacPicker;
use crate::media::{Definition, PickError};

/// What Alice told the server since the last record, with a place for each
/// change of her share.
fn told(stage: &Stage) -> (Vec<(ShareSource, ShareAudio)>, Vec<ClientMessage>) {
    let sent = stage.alice.app.sent().take_messages().into_iter();
    let (mut changes, mut others) = (Vec::new(), Vec::new());
    for message in sent {
        match message {
            ClientMessage::Video(VideoRequest::UpdateShare { source, audio }) => {
                changes.push((source, audio));
            }
            other => others.push(other),
        }
    }
    (changes, others)
}

impl Stage {
    /// The launcher at the settings of the share in progress, after its list
    /// (F458).
    async fn change(&mut self) {
        self.launcher(LauncherIntent::Change);
        self.launcher_is("the shared source chosen", |open| match &open.body {
            LauncherBodyView::Sources { tiles, .. } => tiles.iter().any(|tile| tile.chosen),
            LauncherBodyView::System(_) => open.forward.intent.is_some(),
            LauncherBodyView::Text(_) | LauncherBodyView::Settings(_) => false,
        })
        .await;
        self.launcher(LauncherIntent::Next);
        self.launcher_is("the settings", |open| {
            matches!(open.body, LauncherBodyView::Settings(_))
        })
        .await;
    }

    /// Back at the choice, once there is something to choose from.
    async fn back(&mut self) {
        self.launcher(LauncherIntent::Back);
        self.launcher_is("the sources", |open| match open.body {
            LauncherBodyView::Sources { .. } | LauncherBodyView::System(_) => true,
            LauncherBodyView::Text(_) | LauncherBodyView::Settings(_) => false,
        })
        .await;
    }

    /// "Share", once the preview has what is to be shared.
    async fn share_change(&mut self) {
        share_shown(&mut self.alice).await;
        self.alice
            .wait("launcher closed", |view| view.launcher.is_none())
            .await;
    }

    /// F486: the share in progress goes on, `tag` alone is encoded, and
    /// nothing at all is told to the server.
    async fn only(&self, tag: u8) {
        let from = self.codecs.shots().len();
        tokio::time::sleep(QUIET).await;
        self.codecs.films(tag).await;
        let shots = self.codecs.shots().split_off(from);
        assert!(shots.iter().all(|shot| shot.0 == tag), "{shots:?}");
        let sent = self.alice.app.sent().take_messages();
        assert!(sent.is_empty(), "told to the server: {sent:?}");
    }
}

/// F456, F486: another window looked at while one is shared and watched: not
/// an image of it is encoded, nothing is told to the server and my own share
/// still shows the old one, until "Share". Witness: the same records then see
/// the new one, without an image of the old one after it, and the viewers and
/// the session have nothing to do.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_of_a_new_source_leaves_before_share() {
    let picker = windows();
    let captures = &picker.captures;
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.on(LauncherTab::Windows).await;
    stage.pick(2).await;
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    stage.codecs.films(2).await;
    stage.shows_mine(2).await;

    stage.quiet().await;
    stage.change().await;
    stage.only(2).await;
    assert_eq!(captures.running(), [2], "nothing more is captured");
    stage.back().await;
    stage.pick(3).await;
    stage.only(2).await;
    stage.launcher(LauncherIntent::Close);
    until("the new one released", || captures.running() == [2]).await;
    stage.shows_mine(2).await;

    stage.change().await;
    stage.back().await;
    stage.pick(3).await;
    // Another quality is that of the source seen, not of the shared one.
    let started = captures.started().len();
    stage.launcher(LauncherIntent::Next);
    stage.launcher(LauncherIntent::SetDefinition(Definition::Hd));
    until("the new one captured again", || {
        captures.started().len() == started + 1 && captures.running() == [2, 3]
    })
    .await;
    stage.only(2).await;
    stage.share_change().await;
    stage.codecs.films(3).await;
    let shots = stage.codecs.shots();
    let first = shots.iter().position(|shot| shot.0 == 3).expect("films");
    let after = shots[first..].iter().map(|shot| shot.0);
    // An image already in an encoder ends there: it is thrown away.
    assert!(after.skip(2).all(|tag| tag == 3), "{shots:?}");
    until("the old one released", || captures.running() == [3]).await;
    stage.shows_mine(3).await;
    let window = (ShareSource::Window, ShareAudio::WithAudio);
    let (changes, others) = told(&stage);
    assert_eq!(changes, [window]);
    assert!(others.is_empty(), "no new offer: {others:?}");
    stage.end().await;
}

/// F456: another quality on macOS: the picker of the system is not opened
/// again, and a second capture of the same screen replaces the first. A
/// change refused in the picker leaves the share as it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_quality_does_not_open_the_system_picker_again() {
    let picker = Arc::new(FakeMacPicker::default());
    let captures = &picker.captures;
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.on(LauncherTab::Screens).await;
    stage.launcher(LauncherIntent::PickInSystem);
    until("the picker open", || picker.openings().len() == 1).await;
    picker.choose(7, ShareSource::Screen);
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    stage.codecs.films(7).await;

    stage.quiet().await;
    stage.change().await;
    stage.launcher(LauncherIntent::SetDefinition(Definition::Hd));
    until("captured beside", || captures.running() == [7, 7]).await;
    stage.only(7).await;
    stage.share_change().await;
    until("one capture again", || captures.running() == [7]).await;
    stage.codecs.films(7).await;
    let screen = (ShareSource::Screen, ShareAudio::WithAudio);
    let (changes, others) = told(&stage);
    assert_eq!(changes, [screen]);
    assert!(others.is_empty(), "no new offer: {others:?}");
    assert_eq!(picker.openings().len(), 1, "never opened again");

    stage.change().await;
    stage.back().await;
    stage.launcher(LauncherIntent::PickInSystem);
    until("the picker open", || picker.openings().len() == 2).await;
    picker.refuse(PickError::Failed("refusé".into()));
    stage
        .launcher_is("the reason", |open| open.problem.is_some())
        .await;
    stage.only(7).await;
    assert_eq!(captures.running(), [7]);
    stage.end().await;
}

/// F454, F456: the sound left out of a share in progress, then put back, is
/// told to the server each time, without choosing the source again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sound_is_left_out_then_put_back_while_sharing() {
    let picker = Arc::new(FakeMacPicker::default());
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.on(LauncherTab::Windows).await;
    stage.launcher(LauncherIntent::PickInSystem);
    until("the picker open", || picker.openings().len() == 1).await;
    picker.choose(5, ShareSource::Window);
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    for (audio, silent) in [(ShareAudio::Silent, true), (ShareAudio::WithAudio, false)] {
        stage.quiet().await;
        stage.change().await;
        stage.launcher(LauncherIntent::ToggleSound);
        until("captured beside", || picker.captures.running().len() == 2).await;
        stage.only(5).await;
        stage.share_change().await;
        stage
            .alice
            .wait("the sound", |view| {
                let sending = view.share.sending.as_ref();
                sending.is_some_and(|sending| sending.live && sending.silent.is_some() == silent)
            })
            .await;
        assert_eq!(told(&stage).0, [(ShareSource::Window, audio)]);
    }
    assert_eq!(picker.openings().len(), 1);
    stage.end().await;
}

/// F459: hidden, my own share is no longer prepared for the screen; put back,
/// it is again; the others receive it all along.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn my_own_share_is_only_prepared_while_it_is_shown() {
    let mut stage = Stage::with_picker(windows()).await;
    stage.on(LauncherTab::Windows).await;
    stage.pick(2).await;
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    let own = stage.alice.app.own_videos();
    let toggle = Intent::Video(VideoIntent::ToggleOwnShare);
    for _ in 0..2 {
        stage.shows_mine(2).await;
        stage.alice.send(toggle.clone());
        until("no image kept", || own.borrow().is_empty()).await;
        stage.codecs.films(2).await;
        stage.alice.send(toggle.clone());
    }
    stage.shows_mine(2).await;
    stage.end().await;
}
