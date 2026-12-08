//! Sons et bandeau des événements de bout en bout (F134 à F138), contre
//! un vrai serveur : expulsion, bannissement, déplacement, sortie du
//! vocal, canal devenu réservé, rôles. Le son entendu est reconnu sur le
//! haut-parleur simulé : celui de la chaîne audio en vocal, ou la sortie
//! ouverte pour lui seul hors du vocal. « Casque coupé » passe en entier.

use std::path::Path;
use std::time::Duration;

use disvoice_protocol::{ChannelAudience, ChannelId, Role, UserId};
use disvoice_server::{Config, RunningServer, ServerOptions, start};

use super::admin::{member_id, redeem};
use super::voice::{Sound, join_salon, next_cue};
use super::{Client, channel};
use crate::app::intent::{AdminIntent, BanChoice, Intent, Moderation};
use crate::app::view::{AppView, MainView, ModalView};
use crate::audio::fake_device::FakeStream;
use crate::audio::{CUE_SAMPLES, CueKind, CueVolume, waveform};

/// Silence après un son, le temps qu'un second aurait suivi.
const QUIET: Duration = Duration::from_millis(400);

/// Serveur avec un canal texte et deux canaux vocaux.
pub(super) async fn server(data: &Path) -> RunningServer {
    let config = Config::from_toml(
        "name = \"Chez nous\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [[channels]]\nname = \"jeux\"\ntype = \"voice\"\n",
    )
    .expect("configuration de test valide");
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .expect("démarrage du serveur")
}

/// Son reconnu au début de `heard` (premier échantillon non nul), joué en
/// entier au volume par défaut.
fn which_cue(heard: &[f32]) -> Option<CueKind> {
    let start = heard
        .iter()
        .position(|sample| *sample != 0.0)?
        .saturating_sub(1);
    let played = heard.get(start..start + CUE_SAMPLES)?;
    let factor = CueVolume::default().factor();
    CueKind::ALL.into_iter().find(|kind| {
        let expected = waveform(*kind);
        played
            .iter()
            .zip(expected.iter())
            .all(|(heard, wanted)| (heard - wanted * factor).abs() < 1e-5)
    })
}

/// Prochain son entendu par la chaîne audio en vocal.
pub(super) async fn heard_in_voice(sound: &mut Sound) -> Option<CueKind> {
    which_cue(&next_cue(sound).await)
}

/// Ce son, puis plus rien en vocal pour le même événement.
pub(super) async fn heard_once(sound: &mut Sound, kind: CueKind) {
    let heard = next_cue(sound).await;
    assert_eq!(which_cue(&heard), Some(kind));
    let tail = heard.get(CUE_SAMPLES..).unwrap_or_default();
    assert!(tail.iter().all(|sample| *sample == 0.0), "{kind:?} suivi");
    let deadline = tokio::time::Instant::now() + QUIET;
    while tokio::time::Instant::now() < deadline {
        let mut block = [0.0; 240];
        sound.speaker.fill(&mut block, |sample| sample);
        assert!(block.iter().all(|sample| *sample == 0.0), "{kind:?} suivi");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Son joué seul, hors du vocal : une sortie s'ouvre pour lui ; aucune
/// autre ne suit pour le même événement.
async fn heard_alone(client: &Client) -> Option<CueKind> {
    let FakeStream::Output { mut source, .. } = client.stream().await else {
        panic!("sortie attendue pour un son hors du vocal");
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut played = vec![0.0_f32; CUE_SAMPLES * 2];
    source.fill(&mut played, |sample| sample);
    tokio::time::sleep(QUIET).await;
    assert!(
        client.streams.try_recv().is_err(),
        "second son hors du vocal"
    );
    let heard = which_cue(&played);
    let start = played.iter().position(|sample| *sample != 0.0).unwrap_or(0);
    let tail = played.get(start + CUE_SAMPLES..).unwrap_or_default();
    assert!(tail.iter().all(|sample| *sample == 0.0), "{heard:?} suivi");
    heard
}

/// Rejoint le salon et ouvre ses périphériques ; le son de l'arrivée est
/// passé.
pub(super) async fn in_salon(client: &mut Client) -> Sound {
    join_salon(client).await;
    let mut sound = Sound::open(client).await;
    assert_eq!(heard_in_voice(&mut sound).await, Some(CueKind::Joined));
    sound
}

pub(super) async fn notice_is(client: &mut Client, text: &str) -> std::sync::Arc<AppView> {
    client
        .wait(text, |view| view.notice.as_deref() == Some(text))
        .await
}

fn offline_status(view: &AppView) -> Option<&str> {
    match &view.main {
        MainView::Offline(offline) => Some(&offline.status),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Server(_) => None,
    }
}

fn channel_id(view: &AppView, name: &str) -> ChannelId {
    channel(view, name).expect("canal").id
}

/// Alice (admin) agit depuis la fiche d'un participant.
pub(super) async fn moderate(alice: &mut Client, action: Moderation, target: UserId) {
    alice.send(Intent::Cancel);
    alice.send(Intent::OpenUser(target));
    alice
        .wait(
            "menu de modération",
            |view| matches!(&view.modal, Some(ModalView::User(card)) if card.moderation.is_some()),
        )
        .await;
    alice.send(Intent::Moderate(action));
}

/// Expulsé, banni : la cible garde sa page « hors ligne », lit le bandeau
/// et entend le son ; le témoin du salon entend le même son.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kick_and_ban_are_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    let (mut bob, mut carol, mut dave) = (
        Client::launch().await,
        Client::launch().await,
        Client::launch().await,
    );
    alice.add_server(&server, "alice").await;
    for (client, name) in [
        (&mut bob, "bob"),
        (&mut carol, "carol"),
        (&mut dave, "dave"),
    ] {
        client.add_server(&server, name).await;
    }
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob_sound = in_salon(&mut bob).await;
    let _carol_sound = in_salon(&mut carol).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));
    let _dave_sound = in_salon(&mut dave).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));

    let carol_id = member_id(&mut alice, "carol").await;
    alice.send(Intent::Admin(AdminIntent::Kick(carol_id)));
    alice.send(Intent::Admin(AdminIntent::Confirm));
    heard_once(&mut bob_sound, CueKind::Kicked).await;
    let view = notice_is(
        &mut carol,
        "Un admin de « Chez nous » vous a expulsé du serveur",
    )
    .await;
    assert_eq!(offline_status(&view), Some("Expulsé par un admin"));
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Kicked));

    let dave_id = member_id(&mut alice, "dave").await;
    alice.send(Intent::Admin(AdminIntent::StartBan(dave_id)));
    alice.send(Intent::Admin(AdminIntent::SelectBan(BanChoice::Permanent)));
    alice.send(Intent::Admin(AdminIntent::ConfirmBan));
    heard_once(&mut bob_sound, CueKind::Banned).await;
    let view = notice_is(
        &mut dave,
        "Un admin de « Chez nous » vous a banni définitivement",
    )
    .await;
    assert_eq!(
        offline_status(&view),
        Some("Banni définitivement de ce serveur")
    );
    assert_eq!(heard_alone(&dave).await, Some(CueKind::Banned));

    for client in [alice, bob, carol, dave] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Déplacé hors du salon puis dedans, puis sorti du vocal : la cible lit
/// le bandeau et entend le son ; le témoin entend « Déplacé (départ) »,
/// « Déplacé (arrivée) », puis « Sorti du vocal ».
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moves_and_removal_are_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let (mut alice, mut bob, mut carol) = (
        Client::launch().await,
        Client::launch().await,
        Client::launch().await,
    );
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carol.add_server(&server, "carol").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob_sound = in_salon(&mut bob).await;
    let mut carol_sound = in_salon(&mut carol).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));
    let view = carol.views.borrow().clone();
    let (salon, jeux) = (channel_id(&view, "salon"), channel_id(&view, "jeux"));
    let carol_id = member_id(&mut alice, "carol").await;

    moderate(&mut alice, Moderation::Move(carol_id, jeux), carol_id).await;
    heard_once(&mut bob_sound, CueKind::MovedOut).await;
    heard_once(&mut carol_sound, CueKind::MovedIn).await;
    notice_is(
        &mut carol,
        "Un admin de « Chez nous » vous a déplacé dans « jeux »",
    )
    .await;

    alice.send(Intent::Moderate(Moderation::Move(carol_id, salon)));
    heard_once(&mut bob_sound, CueKind::MovedIn).await;
    heard_once(&mut carol_sound, CueKind::MovedIn).await;
    notice_is(
        &mut carol,
        "Un admin de « Chez nous » vous a déplacé dans « salon »",
    )
    .await;

    alice.send(Intent::Moderate(Moderation::RemoveFromVoice(carol_id)));
    heard_once(&mut bob_sound, CueKind::Removed).await;
    let view = notice_is(
        &mut carol,
        "Un admin de « Chez nous » vous a sorti du canal vocal",
    )
    .await;
    assert!(view.voice.is_none());
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Removed));

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Canal devenu réservé : le membre qui en sort lit le bandeau et entend
/// « Sorti du vocal » ; l'admin resté entend « Départ ». Nommé admin hors
/// du vocal, puis rétrogradé dans le canal réservé : la cible ne voit que
/// « retiré le rôle admin ».
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reserved_channel_and_roles_are_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let (mut alice, mut bob, mut carol) = (
        Client::launch().await,
        Client::launch().await,
        Client::launch().await,
    );
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carol.add_server(&server, "carol").await;
    redeem(&mut alice, &token.to_hex()).await;
    assert_eq!(
        alice.views.borrow().notice,
        None,
        "jeton : pas de « nommé »"
    );
    let mut alice_sound = in_salon(&mut alice).await;
    let _bob_sound = in_salon(&mut bob).await;
    assert_eq!(
        heard_in_voice(&mut alice_sound).await,
        Some(CueKind::Joined)
    );

    let salon = channel_id(&alice.views.borrow().clone(), "salon");
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::SetChannelAudience(
        salon,
        ChannelAudience::Admins,
    )));
    heard_once(&mut alice_sound, CueKind::Left).await;
    notice_is(
        &mut bob,
        "Le canal « salon » de « Chez nous » est maintenant réservé aux admins : vous avez quitté son vocal",
    )
    .await;
    assert_eq!(heard_alone(&bob).await, Some(CueKind::Removed));

    let carol_id = member_id(&mut alice, "carol").await;
    alice.send(Intent::Admin(AdminIntent::SetRole(carol_id, Role::Admin)));
    notice_is(&mut carol, "Un admin de « Chez nous » vous a nommé admin").await;
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Promoted));
    let mut carol_sound = in_salon(&mut carol).await;
    assert_eq!(
        heard_in_voice(&mut alice_sound).await,
        Some(CueKind::Joined)
    );

    alice.send(Intent::Admin(AdminIntent::SetRole(carol_id, Role::Member)));
    heard_once(&mut carol_sound, CueKind::Demoted).await;
    heard_once(&mut alice_sound, CueKind::Left).await;
    let demoted = "Un admin de « Chez nous » vous a retiré le rôle admin";
    carol
        .wait("rétrogradée, hors du vocal", |view| {
            view.voice.is_none() && view.notice.as_deref() == Some(demoted)
        })
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(carol.views.borrow().notice.as_deref(), Some(demoted));

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// F137, F138 : « Casque coupé » passe en entier sur la chaîne audio en
/// vocal ; « Casque rétabli » est entendu, le casque déjà rouvert.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_deafened_cue_is_heard_in_full() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let mut sound = in_salon(&mut alice).await;
    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Deafened).await;
    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Undeafened).await;
    alice.send(Intent::ToggleMic);
    heard_once(&mut sound, CueKind::MicMuted).await;
    alice.shutdown().await;
    server.shutdown().await;
}
