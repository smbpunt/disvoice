//! What turns a camera off (F476, F486), each cause for real: its light goes
//! out, and it never comes back by itself.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    BanDuration, ChannelId, ClientMessage, Nickname, SharePolicy, VideoDefinition, VideoLimits,
    VideoRequest, WebcamDefinition, WebcamsPerChannel,
};

use super::super::share_faults::until;
use super::super::voice::connected;
use super::super::{WAIT, server_on, shown};
use super::stage::{QUIET, Stage, about_webcam};
use crate::app::command::WebcamChoice;
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, WebcamIntent};
use crate::app::runtime::ShareBackend;
use crate::app::runtime::share::ShareDriver;
use crate::app::view::{AppView, CameraPreviewView, WebcamSendingView};
use crate::connection::{ConnectRequest, connect};
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::media::fake::camera::FakeCameras;
use crate::media::fake_backend::FakeShareSystem;

fn webcam_right(stage: &Stage, policy: SharePolicy) -> ClientMessage {
    ClientMessage::Video(VideoRequest::SetChannelWebcam {
        channel_id: stage.salon,
        policy,
    })
}

/// Alice chooses her camera until she knows she has the right again.
async fn right_given_back(stage: &mut Stage) {
    let chosen = async {
        while stage.alice.views.borrow().webcam.preview == CameraPreviewView::Off {
            stage.choose(1, VideoDefinition::P480);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let chosen = tokio::time::timeout(WAIT, chosen).await;
    chosen.expect("camera accepted");
}

/// Alice is in voice in this channel, as she sees it.
async fn in_channel(stage: &mut Stage, channel: ChannelId) {
    let here = |view: &AppView| {
        let place = view.voice.as_ref().map(|bar| bar.channel);
        connected(view) && place == Some(channel)
    };
    stage.alice.wait("in the channel", here).await;
}

/// F453, F469: the right withdrawn then given back while the tab is shown: the
/// cameras are read again, one plugged in meanwhile included.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_cameras_are_read_again_once_the_right_is_back() {
    fn cameras(view: &AppView) -> usize {
        let open = view.launcher.as_ref();
        open.map_or(0, |open| open.tiles().len())
    }
    let mut stage = Stage::set().await;
    stage.cameras.plug(&[1]);
    stage.on(LauncherTab::Cameras).await;
    stage
        .alice
        .wait("a camera", |view| cameras(view) == 1)
        .await;
    let nobody = webcam_right(&stage, SharePolicy::Nobody);
    stage.bob_asks(nobody).await;
    stage
        .alice
        .wait("no right", |view| cameras(view) == 0)
        .await;
    stage.cameras.plug(&[1, 2]);
    let everyone = webcam_right(&stage, SharePolicy::Everyone);
    stage.bob_asks(everyone).await;
    stage.alice.wait("both", |view| cameras(view) == 2).await;
    assert!(stage.cameras.lights().is_empty());
    stage.end().await;
}

/// F486: a camera seen in the launcher alone is released when another one is
/// chosen, when the launcher or its tab is closed, when the right is withdrawn
/// and when the channel is left. Closed while the camera opens, it does not
/// stay on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_of_the_launcher_is_released_when_its_use_ends() {
    let mut stage = Stage::set().await;
    stage.preview(1).await;
    stage.preview(2).await;
    let cameras = stage.cameras.clone();
    until("the first camera released", || !cameras.is_on(1)).await;
    stage.launcher(LauncherIntent::Close);
    stage.off(2).await;

    stage.cameras.hold_openings(true);
    stage.choose(1, VideoDefinition::P480);
    until("an opening under way", || cameras.openings_held() == 1).await;
    stage.launcher(LauncherIntent::Close);
    stage.cameras.hold_openings(false);
    stage.off(1).await;

    stage.preview(1).await;
    let nobody = webcam_right(&stage, SharePolicy::Nobody);
    stage.bob_asks(nobody).await;
    stage.off(1).await;
    // Without the right, it is not even opened.
    let openings = stage.openings();
    stage.choose(1, VideoDefinition::P480);
    let notice = "Vous n'avez pas le droit d'allumer votre webcam dans ce canal";
    let refused = |view: &AppView| {
        let cameras = view.launcher.as_ref().and_then(|open| open.tabs.last());
        cameras.is_some_and(|tab| tab.blocked.as_deref() == Some(notice))
    };
    stage.alice.wait("the right said", refused).await;
    assert_eq!(stage.openings(), openings);

    let everyone = webcam_right(&stage, SharePolicy::Everyone);
    stage.bob_asks(everyone).await;
    right_given_back(&mut stage).await;
    stage.preview(1).await;
    stage.alice.send(Intent::LeaveVoice);
    stage.off(1).await;
    stage.end().await;
}

/// F476, F486: turned off by its owner, by an administrator, by the right of
/// the channel, by an unplugged camera or by leaving: the camera is released
/// and the server knows it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_releases_its_camera_however_it_ends() {
    let mut stage = Stage::set().await;
    let alice = stage.alice_id;
    stage.film(1).await;
    stage.act(WebcamIntent::Stop);
    stage.announced_off().await;
    stage.off(1).await;

    stage.film(1).await;
    let stop = VideoRequest::StopWebcam { user_id: alice };
    stage.bob_asks(ClientMessage::Video(stop)).await;
    stage.off(1).await;
    let notice = stage.alice.views.borrow().notice.clone().expect("said");
    assert_eq!(notice.text, "Un admin a éteint votre webcam");
    // It stays before the next important text until it is closed (F559).
    stage.alice.send(notice.dismiss);

    stage.film(1).await;
    stage.cameras.unplug();
    stage.announced_off().await;
    stage.off(1).await;
    let notice = stage.alice.views.borrow().said().map(str::to_owned);
    let gone = "La caméra n'est plus disponible : webcam éteinte";
    assert_eq!(notice.as_deref(), Some(gone));

    stage.film(1).await;
    let openings = stage.openings();
    let other = stage.other_channel().await;
    let moved = ClientMessage::MoveVoice {
        user_id: alice,
        channel_id: other,
    };
    stage.bob_asks(moved).await;
    stage.off(1).await;
    // The camera goes off before Alice knows that she moved: until then, going
    // back to the channel where she believes she is does nothing.
    in_channel(&mut stage, other).await;
    let back = stage.salon;
    stage.alice.send(Intent::JoinVoice(back));
    in_channel(&mut stage, back).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(stage.openings(), openings, "never by itself");

    stage.film(1).await;
    let nobody = webcam_right(&stage, SharePolicy::Nobody);
    stage.bob_asks(nobody).await;
    stage.off(1).await;
    stage.end().await;
}

/// F476: removed from voice, kicked, banned.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_ends_with_the_voice_of_its_owner() {
    for (count, sanction) in [
        |user_id| ClientMessage::RemoveFromVoice { user_id },
        |user_id| ClientMessage::Kick { user_id },
        |user_id| ClientMessage::Ban {
            user_id,
            duration: BanDuration::Permanent,
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut stage = Stage::set().await;
        stage.film(1).await;
        stage.bob_asks(sanction(stage.alice_id)).await;
        stage.off(1).await;
        assert_eq!(stage.openings(), 1, "sanction {count}");
        stage.end().await;
    }
}

/// F476: the same account connected from another device: the first one is
/// disconnected, and its camera goes off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_ends_when_its_owner_connects_elsewhere() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    let (identity, _) = Identity::load_or_create(stage.alice.dir.path()).expect("identity");
    let elsewhere = tempfile::tempdir().expect("temporary folder");
    let mut known = KnownServers::load(elsewhere.path()).expect("known servers");
    let port = stage.port();
    let request = ConnectRequest {
        address: crate::address::ServerAddress::new("127.0.0.1", port).expect("address"),
        nickname: Nickname::new("alice").expect("nickname"),
        password: None,
    };
    let _second = connect(&request, &identity, &mut known)
        .await
        .expect("second device");
    stage.off(1).await;
    stage.end().await;
}

/// F470, F486: the server refuses the webcam: said, and its camera released.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_webcam_releases_its_camera() {
    let mut stage = Stage::set().await;
    let one = VideoLimits {
        webcams_per_channel: WebcamsPerChannel::new(1).unwrap(),
        ..VideoLimits::default()
    };
    stage.set_limits(one).await;
    let bob_films = ClientMessage::Video(VideoRequest::StartWebcam);
    stage.bob_asks(bob_films).await;
    stage.preview(1).await;
    stage.share();
    let refused = "Webcam refusée : ce canal a déjà toutes ses webcams";
    stage
        .alice
        .wait("the refusal said", |view| view.said() == Some(refused))
        .await;
    stage.off(1).await;
    assert!(stage.codecs.shots().is_empty());
    stage.end().await;
}

/// F476: the server lost, then found again with the channel: the camera went
/// off, and nothing turns it on again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_does_not_come_back_with_the_server() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    let port = stage.stop_server().await;
    until("the camera released", || !stage.cameras.is_on(1)).await;
    stage.alice.app.sent().take_messages();

    stage.server = Some(server_on(stage.data.path(), port).await);
    let alice = &mut stage.alice;
    alice
        .wait("the server found again", |view| {
            shown(view).is_some_and(|server| server.banner.is_none())
                && view
                    .share
                    .button
                    .as_ref()
                    .is_some_and(|button| button.intent.is_some())
        })
        .await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(alice.views.borrow().webcam.sending, WebcamSendingView::Off);
    let sent = alice.app.sent().take_messages();
    assert!(!sent.iter().any(about_webcam), "{sent:?}");
    assert!(!stage.cameras.is_on(1));
    assert_eq!(stage.cameras.lights().len(), 2, "on once, off once");
    // Witness: chosen again, it is opened again.
    stage.preview(1).await;
    stage.end().await;
}

/// F486: the application closed, its camera in the launcher or filming for the
/// channel: the light is out when it has finished closing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closing_the_application_releases_the_camera() {
    for filming in [false, true] {
        let mut stage = Stage::set().await;
        match filming {
            false => stage.preview(1).await,
            true => stage.film(1).await,
        }
        let cameras = stage.cameras.clone();
        stage.alice.shutdown().await;
        assert!(!cameras.is_on(1), "filming: {filming}");
    }
}

/// F486: the application closed right when a camera has just opened, before
/// anyone took it: released all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_camera_that_opens_during_the_closing_does_not_stay_on() {
    let cameras = FakeCameras::default();
    let system = Arc::new(FakeShareSystem::new(1));
    let backend = ShareBackend {
        picker: Arc::clone(&system) as _,
        codecs: system,
        cameras: Some(Arc::new(cameras.clone())),
    };
    let (mut driver, _feeds) = ShareDriver::new(Some(backend));
    assert!(driver.webcam.open_preview(WebcamChoice {
        camera: FakeCameras::key(1),
        definition: WebcamDefinition::MAX,
    }));
    until("the camera on", || cameras.is_on(1)).await;
    // Its answer waits for an engine that no longer reads it.
    tokio::time::sleep(QUIET).await;
    driver.webcam.release();
    driver.give_up_wakes();
    driver.webcam.all_off().await;
    assert!(!cameras.is_on(1));
}
