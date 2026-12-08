//! Partage d'écran de bout en bout, depuis l'application, contre un vrai
//! serveur, avec le faux système de partage (mire et codec de test) :
//! partager, regarder et recevoir l'image, basculer, arrêt par un admin
//! (F117, F120, F124), source fermée (F124), partage sans son (F122).

use std::sync::Arc;

use disvoice_protocol::{ShareSource, UserId};

use super::admin::redeem;
use super::voice::join_salon;
use super::{Client, WAIT, channel};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::runtime::ShareBackend;
use crate::app::view::{AppView, PickerStageView, ShareItemView};
use crate::media::fake::read_pattern;
use crate::media::fake_backend::{FakePick, FakeShareSystem};
use crate::media::{
    CaptureRequest, Definition, ShareSupport, Smoothness, SourceKey, SourceOption, SourceTitle,
    UnavailableReason,
};

/// Client avec le faux système de partage, mire `tag`.
pub(super) async fn sharing_client(tag: u8) -> (Client, Arc<FakeShareSystem>) {
    client_on(FakeShareSystem::new(tag)).await
}

/// Client avec ce faux système de partage.
pub(super) async fn client_on(system: FakeShareSystem) -> (Client, Arc<FakeShareSystem>) {
    let system = Arc::new(system);
    let backend = ShareBackend {
        picker: Arc::clone(&system) as _,
        codecs: Arc::clone(&system) as _,
    };
    (Client::launch_sharing(backend).await, system)
}

/// Partages affichés dans le salon.
pub(super) fn shares(view: &AppView) -> Vec<ShareItemView> {
    channel(view, "salon").map_or_else(Vec::new, |item| item.shares.clone())
}

/// Identifiant d'un participant du salon, d'après la liste des canaux.
pub(super) async fn participant(client: &mut Client, name: &str) -> UserId {
    let view = client
        .wait("participant du salon", |view| {
            channel(view, "salon")
                .is_some_and(|item| item.participants.iter().any(|p| p.name == name))
        })
        .await;
    channel(&view, "salon")
        .and_then(|item| item.participants.iter().find(|p| p.name == name))
        .expect("participant")
        .user
}

/// Partage de l'écran, choisi dans le « sélecteur du système ».
pub(super) async fn share(client: &mut Client) {
    client
        .wait("« Partager » proposé", |view| {
            view.share
                .button
                .as_ref()
                .is_some_and(|button| button.enabled)
        })
        .await;
    client.send(Intent::Share(ShareIntent::Open));
    client
        .wait("sélecteur du système à ouvrir", |view| {
            view.share
                .picker
                .as_ref()
                .is_some_and(|picker| picker.stage == PickerStageView::System)
        })
        .await;
    client.send(Intent::Share(ShareIntent::OpenSystemPicker));
    client
        .wait("partage en cours", |view| {
            view.share
                .sending
                .as_ref()
                .is_some_and(|sending| sending.live)
        })
        .await;
}

/// Attend une image décodée de la mire `tag` dans la vue vidéo.
pub(super) async fn frame_tagged(client: &Client, tag: u8) {
    let mut video = client.app.video();
    let seen = tokio::time::timeout(WAIT, async {
        loop {
            let frame = video.borrow_and_update().clone();
            if frame.is_some_and(|frame| read_pattern(&frame).0 == tag) {
                return;
            }
            video.changed().await.expect("moteur actif");
        }
    });
    seen.await.expect("image de la mire reçue");
}

/// Regarde le partage de `sharer` et attend son image.
pub(super) async fn watch(client: &mut Client, sharer: UserId, tag: u8) {
    client
        .wait("partage proposé", |view| {
            shares(view)
                .iter()
                .any(|item| item.sharer == sharer && item.can_watch)
        })
        .await;
    client.send(Intent::Share(ShareIntent::Watch(sharer)));
    client
        .wait("partage regardé", |view| {
            view.share
                .viewer
                .as_ref()
                .is_some_and(|viewer| viewer.sharer == sharer && !viewer.waiting)
        })
        .await;
    frame_tagged(client, tag).await;
}

/// Alice partage, Bob regarde et reçoit l'image ; un admin arrête le
/// partage : Alice et Bob le voient (F117, F120, F124).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn alice_shares_bob_watches_and_an_admin_stops_it() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    let mut carole = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    redeem(&mut carole, &token.to_hex()).await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut carole, "alice").await;

    share(&mut alice).await;
    watch(&mut bob, alice_id, 1).await;

    carole
        .wait("« Arrêter » proposé à l'admin", |view| {
            shares(view)
                .iter()
                .any(|item| item.sharer == alice_id && item.can_stop && !item.can_watch)
        })
        .await;
    carole.send(Intent::Share(ShareIntent::StopOther(alice_id)));
    alice
        .wait("Alice prévenue", |view| {
            view.share.sending.is_none()
                && view.notice.as_deref()
                    == Some("Un admin de « Chez nous » a arrêté votre partage d'écran")
        })
        .await;
    // Témoin : il le voit, sans bandeau (F136).
    bob.wait("Bob le voit", |view| {
        view.share.viewer.is_none() && shares(view).is_empty() && view.notice.is_none()
    })
    .await;
    assert!(bob.app.video().borrow().is_none(), "plus d'image montrée");

    alice.shutdown().await;
    bob.shutdown().await;
    carole.shutdown().await;
    server.shutdown().await;
}

/// Bob bascule d'un partage à l'autre ; le partage sans son est signalé
/// (F122) ; une source fermée arrête le partage, annoncé à tous ; quitter
/// le vocal arrête le partage.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn switching_silent_share_source_end_and_leaving_voice() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let (mut alice, alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    let (mut carole, _carole_system) = sharing_client(3).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    for client in [&mut alice, &mut bob, &mut carole] {
        join_salon(client).await;
    }
    let alice_id = participant(&mut bob, "alice").await;
    let carole_id = participant(&mut bob, "carole").await;

    alice_system.will_pick(FakePick::Pattern {
        tag: 1,
        audio: false,
    });
    share(&mut alice).await;
    let silent = alice.views.borrow().share.sending.clone();
    assert!(silent.is_some_and(|sending| sending.silent.is_some()));
    share(&mut carole).await;

    watch(&mut bob, alice_id, 1).await;
    let view = bob.views.borrow().clone();
    let viewer = view.share.viewer.as_ref().expect("partage regardé");
    assert_eq!(
        viewer.status.as_deref(),
        Some("Sans son"),
        "partage sans son signalé"
    );
    assert!(
        shares(&view)
            .iter()
            .any(|item| item.sharer == alice_id && item.silent)
    );
    // Bascule : un seul partage regardé, l'image change de mire.
    watch(&mut bob, carole_id, 3).await;
    let view = bob.views.borrow().clone();
    let watched: Vec<_> = shares(&view)
        .into_iter()
        .filter(|item| item.watching)
        .collect();
    assert_eq!(watched.len(), 1);
    assert_eq!(watched[0].sharer, carole_id);

    // La fenêtre partagée par Alice se ferme.
    alice_system.end_source();
    alice
        .wait("partage arrêté et dit", |view| {
            view.share.sending.is_none()
                && view.notice.as_deref()
                    == Some("La source partagée s'est fermée : partage arrêté")
        })
        .await;
    bob.wait("arrêt annoncé", |view| {
        !shares(view).iter().any(|item| item.sharer == alice_id)
    })
    .await;

    // Carole quitte le vocal : son partage s'arrête, Bob ne regarde plus.
    carole.send(Intent::LeaveVoice);
    carole
        .wait("plus de partage", |view| view.share.sending.is_none())
        .await;
    bob.wait("partage parti", |view| {
        shares(view).is_empty() && view.share.viewer.is_none()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    carole.shutdown().await;
    server.shutdown().await;
}

/// Sélecteur dessiné par le client (Windows) : sources listées, choix
/// annulé puis choix d'une fenêtre ; système sans partage : bouton
/// indisponible avec sa raison (F129).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_drawn_picker_and_unavailable_system() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let window = |key: u64, title: &str| SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Window,
        title: SourceTitle::Window(title.to_owned()),
        process: Some("notes.exe".to_owned()),
        minimized: false,
    };
    let system = FakeShareSystem::new(1).with_sources(vec![window(7, "Notes"), window(8, "Plan")]);
    let (mut alice, alice_system) = client_on(system).await;
    let missing = UnavailableReason::MissingComponent {
        component: "Media Foundation",
    };
    let (mut bob, _) = client_on(FakeShareSystem::unavailable(ShareSupport::Unavailable(
        missing,
    )))
    .await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;

    let view = bob.views.borrow().clone();
    let button = view.share.button.as_ref().expect("bouton dans le vocal");
    assert!(!button.enabled);
    assert_eq!(
        button.hint,
        "Partage d'écran indisponible : composant du système manquant : Media Foundation"
    );

    let listed = |view: &AppView| {
        view.share.picker.as_ref().is_some_and(
            |picker| matches!(&picker.stage, PickerStageView::List(items) if items.len() == 2),
        )
    };
    alice_system.will_pick(FakePick::Cancel);
    alice.send(Intent::Share(ShareIntent::Open));
    alice.wait("sources listées", listed).await;
    alice.send(Intent::Share(ShareIntent::Pick(0)));
    alice
        .wait("choix annulé, sans message", |view| {
            view.share.picker.is_none() && view.share.sending.is_none() && view.notice.is_none()
        })
        .await;

    alice_system.will_pick(FakePick::Pattern {
        tag: 1,
        audio: true,
    });
    alice.send(Intent::Share(ShareIntent::Open));
    alice.wait("sources listées", listed).await;
    alice.send(Intent::Share(ShareIntent::ToggleDefinition));
    alice.send(Intent::Share(ShareIntent::ToggleSmoothness));
    alice.send(Intent::Share(ShareIntent::Pick(1)));
    alice
        .wait("fenêtre partagée", |view| {
            view.share.sending.as_ref().is_some_and(|sending| {
                sending.live && sending.silent.is_none() && sending.label.contains("fenêtre")
            })
        })
        .await;
    // La source choisie est désignée par sa clé, la qualité (F121) arrive
    // jusqu'à la capture.
    assert_eq!(
        alice_system.picked(),
        [Some(SourceKey(7)), Some(SourceKey(8))]
    );
    assert_eq!(
        alice_system.capture_requests().last(),
        Some(&CaptureRequest {
            max_size: Definition::Source.max_size(),
            frame_rate: Smoothness::Fluid.frame_rate(),
        })
    );

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
