//! Partage d'écran de bout en bout quand ça se passe mal, contre un vrai
//! serveur : session vidéo perdue puis rouverte, décodeur en panne, image
//! trop lourde pour le plafond (F125), limite de partages du canal (F118).

use super::share::{client_on, frame_tagged, participant, share, sharing_client, watch};
use super::voice::join_salon;
use super::{Client, WAIT};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::view::PickerStageView;
use crate::media::fake_backend::FakeShareSystem;

/// Attend que l'image montrée disparaisse, puis revienne avec la mire
/// `tag` : la session a été rouverte et le partage redemandé.
async fn image_comes_back(client: &Client, tag: u8) {
    let mut video = client.app.video();
    let cleared = tokio::time::timeout(WAIT, async {
        while video.borrow_and_update().is_some() {
            video.changed().await.expect("moteur actif");
        }
    });
    cleared.await.expect("image retirée pendant la reprise");
    frame_tagged(client, tag).await;
}

/// Session vidéo perdue sous Bob (comme un échec ICE) : une nouvelle
/// session s'ouvre, le partage est redemandé (`watch_share`) et l'image
/// revient, sans message.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_screen_session_is_reopened_and_the_image_comes_back() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    watch(&mut bob, alice_id, 1).await;

    bob.app.lose_screen_session();
    image_comes_back(&bob, 1).await;
    let view = bob.views.borrow().clone();
    assert!(view.notice.is_none(), "reprise silencieuse : {view:?}");
    let viewer = view
        .share
        .viewer
        .as_ref()
        .expect("partage toujours regardé");
    assert_eq!(viewer.sharer, alice_id);

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Décodeur impossible à créer au moment de regarder : l'échec est dit, le
/// serveur cesse d'envoyer (`unwatch_share`), rien ne reste affiché.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_decoder_failure_is_explained() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, bob_system) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    bob.wait("partage proposé", |view| {
        super::share::shares(view)
            .iter()
            .any(|item| item.sharer == alice_id && item.can_watch)
    })
    .await;

    bob_system.break_decoder();
    bob.send(Intent::Share(ShareIntent::Watch(alice_id)));
    bob.wait("échec dit", |view| {
        view.share.viewer.is_none()
            && view.notice.as_deref()
                == Some(
                    "Impossible d'afficher le partage : codec vidéo : décodeur de test en panne",
                )
    })
    .await;
    assert!(bob.app.video().borrow().is_none());

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F125 : images clés trop lourdes pour le plafond du serveur : la relève
/// de l'état d'envoi le dit au partageur, en clair.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_too_large_for_the_cap_is_reported_to_the_sharer() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) =
        client_on(FakeShareSystem::new(1).with_bloated_keyframes()).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    share(&mut alice).await;
    alice
        .wait("image trop lourde signalée", |view| {
            view.share
                .sending
                .as_ref()
                .and_then(|sending| sending.error.as_deref())
                .is_some_and(|error| error.contains("Mbit/s"))
        })
        .await;

    alice.shutdown().await;
    server.shutdown().await;
}

/// F118 : trois partages en cours dans le salon ; le quatrième est refusé
/// par le serveur, et le refus est dit en clair.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fourth_share_in_a_channel_is_refused_by_the_server() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let mut clients = Vec::new();
    for (tag, name) in [(1, "alice"), (2, "bob"), (3, "carole"), (4, "dave")] {
        let (mut client, _system) = sharing_client(tag).await;
        client.add_server(&server, name).await;
        join_salon(&mut client).await;
        clients.push(client);
    }
    let (sharing, last) = clients.split_at_mut(3);
    for client in sharing.iter_mut() {
        share(client).await;
    }
    let dave = &mut last[0];
    dave.wait("trois partages vus", |view| {
        super::share::shares(view).len() == 3
    })
    .await;
    dave.send(Intent::Share(ShareIntent::Open));
    dave.wait("sélecteur du système à ouvrir", |view| {
        view.share
            .picker
            .as_ref()
            .is_some_and(|picker| picker.stage == PickerStageView::System)
    })
    .await;
    dave.send(Intent::Share(ShareIntent::OpenSystemPicker));
    dave.wait("refus dit", |view| {
        view.share.sending.is_none()
            && view.notice.as_deref()
                == Some("Partage refusé : trois partages sont déjà en cours dans ce canal")
    })
    .await;

    for client in clients {
        client.shutdown().await;
    }
    server.shutdown().await;
}
