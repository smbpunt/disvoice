//! The server lost, or left by order, while the webcam is on, end to end (F561):
//! the webcam ends with its server, and nothing is said of it.

use std::sync::{Arc, Mutex};

use disvoice_protocol::{BanDuration, ClientMessage};
use tokio::task::JoinHandle;

use super::super::share_faults::until;
use super::super::{Client, server_on, shown};
use super::stage::{QUIET, Stage};

/// The banners seen from now on, in order: one replaced at once may be missed,
/// the last one never.
struct Banners {
    seen: Arc<Mutex<Vec<String>>>,
    reading: JoinHandle<()>,
}

impl Banners {
    fn of(client: &Client) -> Self {
        let mut views = client.app.views();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let reading = tokio::spawn(async move {
            loop {
                let notice = views.borrow_and_update().said().map(str::to_owned);
                if let Some(notice) = notice {
                    let mut seen = kept.lock().unwrap();
                    if seen.last() != Some(&notice) {
                        seen.push(notice);
                    }
                }
                if views.changed().await.is_err() {
                    return;
                }
            }
        });
        Self { seen, reading }
    }

    /// Those shown once nothing more can come.
    async fn all(self) -> Vec<String> {
        tokio::time::sleep(QUIET).await;
        self.reading.abort();
        self.seen.lock().unwrap().clone()
    }
}

/// F561: the server stops, then comes back: no banner at all.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_restarts_says_nothing_of_the_webcam() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    let banners = Banners::of(&stage.alice);
    let port = stage.stop_server().await;
    let cameras = stage.cameras.clone();
    until("the camera released", || !cameras.is_on(1)).await;
    stage.server = Some(server_on(stage.data.path(), port).await);
    stage
        .alice
        .wait("the server found again", |view| {
            shown(view).is_some_and(|server| server.banner.is_none())
        })
        .await;
    assert_eq!(banners.all().await, Vec::<String>::new());
    stage.end().await;
}

/// F561: the video link falls at the moment the server does: the webcam cannot
/// resume, but it is the server that is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_video_link_lost_with_its_server_is_not_said() {
    for _ in 0..5 {
        let mut stage = Stage::set().await;
        stage.film(1).await;
        let banners = Banners::of(&stage.alice);
        let kick = ClientMessage::Kick {
            user_id: stage.alice_id,
        };
        stage.bob.send(kick).await.expect("sent by Bob");
        for _ in 0..2 {
            stage.alice.app.lose_screen_session();
            tokio::time::sleep(std::time::Duration::from_micros(500)).await;
        }
        stage.off(1).await;
        let banner = "Un modérateur de « Chez nous » vous a expulsé du serveur";
        assert_eq!(banners.all().await, [banner]);
        stage.end().await;
    }
}

/// F561: taken out of voice, kicked or banned: the banner of the admin is the
/// only one, and it stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_order_of_an_admin_is_all_that_is_said() {
    let orders = [
        (
            (|user_id| ClientMessage::RemoveFromVoice { user_id }) as fn(_) -> _,
            "Un modérateur de « Chez nous » vous a sorti du canal vocal",
        ),
        (
            |user_id| ClientMessage::Kick { user_id },
            "Un modérateur de « Chez nous » vous a expulsé du serveur",
        ),
        (
            |user_id| ClientMessage::Ban {
                user_id,
                duration: BanDuration::Permanent,
            },
            "Un modérateur de « Chez nous » vous a banni définitivement",
        ),
    ];
    for (order, banner) in orders {
        let mut stage = Stage::set().await;
        stage.film(1).await;
        let banners = Banners::of(&stage.alice);
        stage.bob_asks(order(stage.alice_id)).await;
        stage.off(1).await;
        assert_eq!(banners.all().await, [banner]);
        let notice = stage.alice.views.borrow().said().map(str::to_owned);
        assert_eq!(notice.as_deref(), Some(banner));
        stage.end().await;
    }
}
