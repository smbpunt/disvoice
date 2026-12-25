//! The launcher end to end, from the application, against a real server, with
//! fake screens, windows and cameras: nothing it shows leaves the client before
//! "Share" (F486), and what it no longer shows is no longer captured.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ClientMessage, ShareAudio, ShareSource, VideoDefinition, VideoKind};

use super::super::share::share_shown;
use super::super::share_faults::until;
use super::stage::{QUIET, Stage};
use crate::app::intent::{DesktopIntent, Intent, LauncherIntent, LauncherTab, WebcamIntent};
use crate::app::view::{
    AppView, CameraPreviewView, LauncherBodyView, LauncherPreviewView, LauncherView,
    SourceTileView, WebcamSendingView,
};
use crate::media::fake::camera::FakeCameras;
use crate::media::fake::read_pattern;
use crate::media::fake_pickers::{FakeMacPicker, FakeWindowsPicker};
use crate::media::{
    CameraAccess, Definition, ScreenName, SourceKey, SourceOption, SourcePicture, SourceTitle,
    VideoFrame, mirrored,
};

/// Label of the image drawn, not in a mirror.
pub(super) fn straight(frame: &VideoFrame) -> u8 {
    read_pattern(frame).0
}

/// Label of the image drawn, seen in a mirror.
pub(super) fn in_a_mirror(frame: &VideoFrame) -> u8 {
    read_pattern(&mirrored(frame).expect("mirrored")).0
}

fn window(key: u64) -> SourceOption {
    SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Window,
        title: SourceTitle::Window(format!("Window {key}")),
        process: None,
    }
}

/// The screen 1 and the windows 2 and 3, listed by the client.
pub(super) fn windows() -> Arc<FakeWindowsPicker> {
    let screen = SourceOption {
        kind: ShareSource::Screen,
        title: SourceTitle::Screen(ScreenName {
            rank: 1,
            primary: true,
            width: 1920,
            height: 1080,
        }),
        ..window(1)
    };
    Arc::new(FakeWindowsPicker::new(vec![screen, window(2), window(3)]))
}

fn tiles(view: &AppView) -> &[SourceTileView] {
    view.launcher.as_ref().map_or(&[], LauncherView::tiles)
}

impl Stage {
    pub(super) async fn launcher_is(&mut self, what: &str, seen: impl Fn(&LauncherView) -> bool) {
        let open = |view: &AppView| view.launcher.as_ref().is_some_and(&seen);
        self.alice.wait(what, open).await;
    }

    /// This tab, once its sources are there.
    pub(super) async fn on(&mut self, tab: LauncherTab) {
        self.launcher(LauncherIntent::Open(tab));
        self.launcher(LauncherIntent::ShowTab(tab));
        self.launcher_is("the tab", |open| {
            let shown = open.tabs.iter().any(|view| view.tab == tab && view.shown);
            let loading = "Recherche des sources…";
            shown && open.body != LauncherBodyView::Text(loading.to_owned())
        })
        .await;
    }

    /// The source `tag` clicked, and seen in the preview.
    pub(super) async fn pick(&self, tag: u8) {
        self.launcher(LauncherIntent::PickSource(SourceKey(tag.into())));
        self.shows(tag, straight).await;
    }

    /// Everything Alice still had to say is said.
    pub(super) async fn quiet(&self) {
        tokio::time::sleep(QUIET).await;
        self.alice.app.sent().take_messages();
    }

    /// F486: nothing encoded, and nothing at all told to the server.
    async fn nothing_left(&self) {
        tokio::time::sleep(QUIET).await;
        let sent = self.alice.app.sent().take_messages();
        assert!(sent.is_empty(), "told to the server: {sent:?}");
        let shots = self.codecs.shots();
        assert!(shots.is_empty(), "encoded: {shots:?}");
    }

    /// The share announced since the last record.
    fn announced(&self) -> Vec<(ShareSource, ShareAudio)> {
        let sent = self.alice.app.sent().take_messages().into_iter();
        let start = sent.filter_map(|message| match message {
            ClientMessage::StartShare { source, audio } => Some((source, audio)),
            _ => None,
        });
        start.collect()
    }
}

/// F486: a screen then a window seen in the launcher, changed, in another
/// quality, closed and chosen again: nothing is encoded and nothing at all is
/// told to the server, and only what the preview shows is captured. Witness:
/// the same records see the window once "Share" is clicked, and it alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_listed_source_leaves_nothing_before_share() {
    let picker = windows();
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    let captures = &picker.captures;
    stage.quiet().await;
    stage.on(LauncherTab::Screens).await;
    assert!(
        tiles(&stage.alice.views.borrow())
            .iter()
            .all(|tile| !tile.chosen)
    );
    stage.nothing_left().await;
    assert!(captures.started().is_empty(), "captured without a click");

    stage.pick(1).await;
    stage.on(LauncherTab::Windows).await;
    until("the screen released", || captures.running().is_empty()).await;
    stage.pick(2).await;
    stage.pick(3).await;
    until("one capture", || captures.running() == [3]).await;
    stage.launcher(LauncherIntent::Next);
    let source = LauncherIntent::SetDefinition(Definition::Source);
    stage.launcher(source);
    until("captured again", || {
        captures.started().len() == 4 && captures.running() == [3]
    })
    .await;
    stage.launcher(LauncherIntent::Back);
    stage.nothing_left().await;
    stage.launcher(LauncherIntent::Close);
    until("everything released", || captures.running().is_empty()).await;
    let preview = stage.alice.app.launcher_preview();
    until("no image kept", || preview.borrow().is_empty()).await;

    stage.on(LauncherTab::Windows).await;
    stage.pick(2).await;
    stage.launcher(LauncherIntent::ToggleSound);
    stage.nothing_left().await;
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    stage.codecs.films(2).await;
    assert!(stage.codecs.shots().iter().all(|shot| shot.0 == 2));
    // F454: the sound left out.
    let silent = (ShareSource::Window, ShareAudio::Silent);
    assert_eq!(stage.announced(), [silent]);
    assert_eq!(captures.running(), [2]);
    stage.end().await;
}

/// F486: the same with the picker of the system (macOS), which stays closed
/// until its button is clicked (F450); given up there or in the launcher,
/// nothing is captured any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_source_of_the_system_picker_leaves_nothing_before_share() {
    let picker = Arc::new(FakeMacPicker::default());
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.quiet().await;
    stage.on(LauncherTab::Windows).await;
    stage.nothing_left().await;
    assert!(picker.openings().is_empty(), "opened without a click");
    for (opening, tag) in [(1, 7), (2, 8)] {
        stage.on(LauncherTab::Windows).await;
        stage.launcher(LauncherIntent::PickInSystem);
        until("the picker open", || picker.openings().len() == opening).await;
        picker.choose(tag, ShareSource::Window);
        stage.shows(tag, straight).await;
        stage.nothing_left().await;
        if opening == 1 {
            stage.launcher(LauncherIntent::Close);
            until("released", || picker.captures.running().is_empty()).await;
        }
    }
    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    stage.codecs.films(8).await;
    assert!(stage.codecs.shots().iter().all(|shot| shot.0 == 8));
    let shared = (ShareSource::Window, ShareAudio::WithAudio);
    assert_eq!(stage.announced(), [shared]);
    stage.end().await;
}

/// F486: a video session already open, encoding for someone, changes nothing:
/// the screen chosen next to the webcam is not in it before "Share".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_source_seen_while_the_webcam_films_is_not_sent() {
    let picker = windows();
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.film(9).await;
    stage.quiet().await;
    stage.on(LauncherTab::Screens).await;
    stage.pick(1).await;
    stage.codecs.films(9).await;
    let sent = stage.alice.app.sent().take_messages();
    assert!(sent.is_empty(), "told to the server: {sent:?}");
    assert!(stage.codecs.shots().iter().all(|shot| shot.0 == 9));

    share_shown(&mut stage.alice).await;
    stage.bob_watches_share().await;
    stage.codecs.films(1).await;
    stage.codecs.films(9).await;
    assert_eq!(stage.announced().len(), 1);
    stage.end().await;
}

/// F480: one's own camera is seen in a mirror, in the launcher and once it
/// films for the channel; what is encoded is never flipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_s_own_camera_is_mirrored_and_what_is_sent_is_not() {
    let mut stage = Stage::set().await;
    stage.preview(1).await;
    let shown = stage.shows(1, in_a_mirror).await;
    assert_ne!(straight(&shown), 1);
    stage.share();
    stage.sending(WebcamSendingView::On).await;
    stage.bob_watches(&[VideoKind::Webcam]).await;
    stage.on(LauncherTab::Cameras).await;
    stage.shows(1, in_a_mirror).await;
    stage.codecs.films(1).await;
    let shots = stage.codecs.shots();
    assert!(shots.iter().all(|shot| shot.0 == 1), "{shots:?}");
    stage.end().await;
}

/// F453, F449: the tab opened, a camera plugged in meanwhile, the access read
/// again: no camera is lit and none is asked for. Refused by the system, a
/// camera says so and the settings can be opened from there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_cameras_tab_lights_no_camera() {
    let mut stage = Stage::set().await;
    stage.cameras.plug(&[1]);
    stage.cameras.set_access(CameraAccess::NotAsked);
    stage.on(LauncherTab::Cameras).await;
    let plugged = |count| move |view: &AppView| tiles(view).len() == count;
    stage.alice.wait("the camera", plugged(1)).await;
    stage.cameras.plug(&[1, 2]);
    stage.alice.wait("both cameras", plugged(2)).await;
    stage.cameras.set_access(CameraAccess::Denied);
    let back = Intent::Desktop(DesktopIntent::Foreground(true));
    stage.alice.send(back.clone());
    stage
        .launcher_is("the refusal", |open| open.camera_settings.is_some())
        .await;
    stage.launcher(LauncherIntent::OpenCameraSettings);
    until("the settings", || stage.cameras.settings_opened() == 1).await;
    tokio::time::sleep(QUIET).await;
    assert!(stage.cameras.lights().is_empty() && stage.cameras.asked().is_empty());

    stage.choose(1, VideoDefinition::P480);
    let denied = "l'accès à la caméra est refusé dans les réglages du système";
    stage
        .launcher_is("the reason", |open| {
            let problem = open.problem.as_deref();
            problem.is_some_and(|text| text.contains(denied))
        })
        .await;
    assert!(stage.cameras.lights().is_empty());
    stage.cameras.set_access(CameraAccess::Granted);
    stage.alice.send(back);
    stage.preview(1).await;
    stage.end().await;
}

/// F486: the camera is released when another tab is shown, when it is
/// unplugged and when the server is lost; coming back to its tab does not turn
/// it on again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_camera_of_the_preview_is_released_with_its_tab_or_its_server() {
    let mut stage = Stage::with_picker(windows()).await;
    for tab in [LauncherTab::Screens, LauncherTab::Windows] {
        stage.preview(1).await;
        stage.on(tab).await;
        stage.off(1).await;
        let openings = stage.openings();
        stage.on(LauncherTab::Cameras).await;
        tokio::time::sleep(QUIET).await;
        assert_eq!(stage.openings(), openings, "{tab:?}");
    }
    stage.preview(1).await;
    stage.cameras.unplug();
    stage.off(1).await;
    stage
        .launcher_is("the camera gone", |open| {
            open.problem.as_deref() == Some("La caméra choisie n'est plus disponible")
        })
        .await;

    stage.preview(1).await;
    stage.stop_server().await;
    stage.off(1).await;
    assert!(stage.alice.views.borrow().launcher.is_none());
    stage.alice.shutdown().await;
}

/// F486: the webcam that films, seen in the launcher too, is released when it
/// is stopped, and the launcher stops showing it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_stopped_while_the_launcher_shows_it_is_released() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    stage.on(LauncherTab::Cameras).await;
    stage.shows(1, in_a_mirror).await;
    stage.act(WebcamIntent::Stop);
    stage.announced_off().await;
    stage.off(1).await;
    let preview = stage.alice.app.launcher_preview();
    until("no image kept", || preview.borrow().is_empty()).await;
    let view = stage.alice.views.borrow().clone();
    assert_eq!(view.webcam.preview, CameraPreviewView::Off);
    assert!(view.launcher.is_some());
    stage.end().await;
}

/// F452: the list is read again every 3 seconds without losing the source
/// chosen, a frozen window keeps its thumbnail; the source closed, the preview
/// says so and nothing can be shared.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refresh_keeps_the_source_until_it_goes() {
    let picker = windows();
    let mut stage = Stage::with_picker(Arc::clone(&picker) as _).await;
    stage.on(LauncherTab::Windows).await;
    stage.pick(2).await;
    let drawn = |view: &AppView| {
        let thumbnail = |tile: &SourceTileView| {
            let picture = tile.picture.as_deref();
            matches!(picture, Some(SourcePicture::Thumbnail(_)))
        };
        tiles(view).iter().all(thumbnail)
    };
    let count = |view: &AppView| tiles(view).len();
    stage
        .alice
        .wait("thumbnails", |view| count(view) == 2 && drawn(view))
        .await;
    picker.freeze(SourceKey(2));
    picker.set_sources(vec![window(2), window(3), window(4)]);
    stage
        .alice
        .wait("the new window", |view| count(view) == 3 && drawn(view))
        .await;
    assert!(tiles(&stage.alice.views.borrow())[0].chosen);
    assert_eq!(picker.captures.running(), [2]);

    picker.captures.end(2);
    let gone = "Cette source n'est plus là : choisissez-en une autre";
    stage
        .launcher_is("the source gone", |open| {
            open.preview == LauncherPreviewView::Text(gone.to_owned())
                && open.forward.intent.is_none()
        })
        .await;
    stage.pick(3).await;
    until("one capture", || picker.captures.running() == [3]).await;
    stage.end().await;
}

/// F486: another camera, chosen while the first one is still being opened by
/// the system: only the last one ends up on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_last_camera_chosen_stays_on() {
    let stage = Stage::set().await;
    stage.cameras.hold_openings(true);
    stage.choose(1, VideoDefinition::P480);
    let cameras: FakeCameras = stage.cameras.clone();
    until("an opening under way", || cameras.openings_held() == 1).await;
    stage.choose(2, VideoDefinition::P480);
    tokio::time::sleep(Duration::from_millis(50)).await;
    stage.cameras.hold_openings(false);
    stage.shows(2, in_a_mirror).await;
    until("the first one off", || !cameras.is_on(1)).await;
    assert!(cameras.is_on(2));
    stage.end().await;
}
