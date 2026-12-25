//! Webcam turned on then turned off by an admin, against a real server: heard
//! once by the others in the channel, never by its owner (F483), who is told
//! and can turn it on again (F477).

use std::time::{Duration, Instant};

use disvoice_protocol::{ClientMessage, Role};

use super::super::alerts::{heard_once, in_salon, notice_is, silent};
use super::super::share::{participant, sharing_client};
use super::super::voice::Sound;
use super::stage::Stage;
use crate::app::intent::{Intent, WebcamIntent};
use crate::app::view::MainView;
use crate::audio::CueKind;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_is_heard_once_and_turned_off_by_an_admin() {
    let mut stage = Stage::set().await;
    let mut alice_sound = Sound::open(&stage.alice).await;
    let (mut carole, _) = sharing_client(3).await;
    let server = stage.server.as_ref().expect("server running");
    carole.add_server(server, "carole").await;
    let mut carole_sound = in_salon(&mut carole).await;
    let carole_id = participant(&mut carole, "carole").await;
    let promoted = ClientMessage::SetRole {
        user_id: carole_id,
        role: Role::Admin,
    };
    stage.bob_asks(promoted).await;
    heard_once(&mut carole_sound, CueKind::Promoted).await;

    // The arrivals, on Alice's side.
    let arrivals = Instant::now();
    while arrivals.elapsed() < Duration::from_millis(600) {
        alice_sound.tick(None, &mut Vec::new());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    silent(&mut alice_sound).await;

    stage.film(1).await;
    heard_once(&mut carole_sound, CueKind::WebcamStarted).await;
    silent(&mut alice_sound).await;

    let alice = stage.alice_id;
    let listed = |view: &crate::app::view::AppView| {
        let MainView::Server(server) = &view.main else {
            return false;
        };
        let channels = server.groups.iter().flat_map(|group| &group.channels);
        let mut webcams = channels.flat_map(|channel| &channel.webcams);
        webcams.any(|webcam| webcam.user == alice)
    };
    carole.wait("the webcam in the list", listed).await;
    carole.send(Intent::Webcam(WebcamIntent::StopOther(alice)));
    notice_is(&mut stage.alice, "Un admin a éteint votre webcam").await;
    stage.off(1).await;
    carole
        .wait("not listed any more", |view| !listed(view))
        .await;
    silent(&mut carole_sound).await;

    // Never by itself; by its owner, at once.
    assert_eq!(stage.openings(), 1);
    stage.film(1).await;
    heard_once(&mut carole_sound, CueKind::WebcamStarted).await;
    carole.shutdown().await;
    stage.end().await;
}
