//! Fichier miroir surveillé, contre un vrai serveur et un vrai fichier :
//! édition appliquée à chaud (F81), fichier invalide ignoré (F82),
//! changement d'un client réécrit (F80), suppression après sauvegarde
//! (F83, F84), réseau au redémarrage seulement (F79).

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelId, ChannelKind, ChannelName, ChannelType, SharePolicy};
use disvoice_server::RunningServer;
use mirror_common::{
    Paths, SETTLE, channel_block, layout_until, log_until, mirror_file, names, start_mirrored,
};

/// Serveur créé depuis un fichier qui décrit #accueil, et la session de
/// son admin ; le serveur a écrit l'identifiant de #accueil.
async fn started(paths: &Paths, admin: &Client) -> (RunningServer, Connection) {
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    let server = start_mirrored(paths).await;
    let chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    (server, chief)
}

/// Fichier tel que réécrit au démarrage : #accueil porte l'id 1.
fn synced_file(admin: &Client, extra: &str) -> String {
    mirror_file(admin, &(channel_block(Some(1), "accueil", "text") + extra))
}

/// F81 : une édition du fichier est appliquée à chaud et vue par un client
/// connecté ; F80 : l'identifiant d'un canal créé par le fichier y est écrit.
#[tokio::test]
async fn an_edit_of_the_file_is_applied_live() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    let text = paths.file_until(|text| text.contains("id = 1")).await;
    assert!(text.contains("# Notes de l'admin, à garder."), "{text}");
    let renamed = synced_file(&admin, "").replace("name = \"accueil\"", "name = \"bienvenue\"")
        + &channel_block(None, "neuf", "voice");
    paths.write(&renamed);
    let channels = layout_until(&mut chief, |channels| names(channels).contains(&"neuf")).await;
    assert_eq!(names(&channels), ["bienvenue", "neuf"]);
    assert_eq!(
        channels[0].id,
        ChannelId::new(1).unwrap(),
        "renommé, pas recréé"
    );
    let written = paths.file_until(|text| text.contains("id = 2")).await;
    assert!(written.contains("# Le canal neuf."), "{written}");
    assert!(written.contains("# Notes de l'admin, à garder."));
    server.shutdown().await;
}

/// F82 : un fichier invalide est ignoré, et jamais écrasé, même quand un
/// client change la configuration.
#[tokio::test]
async fn an_invalid_file_is_ignored_and_left_intact() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let before = chief.get_config().await.unwrap();
    let invalid = synced_file(&admin, "").replace("type = \"text\"", "type = \"vidéo\"");
    paths.write(&invalid);
    // Erreur claire dans les logs : le fichier, la ligne et la raison.
    let file = paths.file.display().to_string();
    let line = log_until(|line| line.contains(&file) && line.contains("invalide")).await;
    assert!(line.contains("ERROR"), "{line}");
    let wrong = invalid
        .lines()
        .position(|line| line.contains("vidéo"))
        .map(|index| index + 1)
        .unwrap();
    assert!(line.contains(&format!("ligne {wrong} :")), "{line}");
    assert!(line.contains("« type »"), "{line}");
    tokio::time::sleep(SETTLE).await;
    assert_eq!(chief.get_config().await.unwrap().revision, before.revision);
    let name = ChannelName::new("pendant").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), invalid);
    server.shutdown().await;
    assert_eq!(paths.read(), invalid, "intact après l'arrêt");
}

/// F80 : un changement fait depuis un client réécrit le fichier, sans
/// perdre les commentaires.
#[tokio::test]
async fn a_client_change_is_written_back_with_comments_kept() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let accueil = ChannelId::new(1).unwrap();
    let name = ChannelName::new("hall").unwrap();
    chief.rename_channel(accueil, name).await.unwrap();
    let name = ChannelName::new("créé par le client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Voice)
        .await
        .unwrap();
    let text = paths
        .file_until(|text| text.contains("créé par le client"))
        .await;
    assert!(text.contains("name = \"hall\""), "{text}");
    assert!(
        text.contains("# Le canal accueil."),
        "commentaire gardé :\n{text}"
    );
    assert!(text.contains("# Notes de l'admin, à garder."));
    assert!(
        text.contains("id = 2"),
        "identifiant du canal créé :\n{text}"
    );
    server.shutdown().await;
}

/// F83, F84 : un canal retiré du fichier est supprimé, après une sauvegarde
/// de la base.
#[tokio::test]
async fn a_removed_channel_is_deleted_after_a_backup() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.write(&synced_file(
        &admin,
        &channel_block(None, "éphémère", "text"),
    ));
    paths.file_until(|text| text.contains("id = 2")).await;
    assert_eq!(paths.backups(), 0);
    paths.write(&synced_file(&admin, ""));
    let channels = layout_until(&mut chief, |channels| channels.len() == 1).await;
    assert_eq!(names(&channels), ["accueil"]);
    assert_eq!(paths.backups(), 1);
    // La sauvegarde est indiquée dans les logs.
    let backups = paths.data.join("backups").display().to_string();
    log_until(|line| line.contains("base sauvegardée") && line.contains(&backups)).await;
    server.shutdown().await;
}

/// F79 : un changement de port est signalé sans effet à chaud ; le reste de
/// la même édition est appliqué, et le fichier garde le nouveau port.
#[tokio::test]
async fn a_port_change_has_no_live_effect() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let edited = synced_file(&admin, "")
        .replace("websocket_port = 0", "websocket_port = 1")
        .replace("name = \"accueil\"", "name = \"bienvenue\"");
    paths.write(&edited);
    layout_until(&mut chief, |channels| names(channels) == ["bienvenue"]).await;
    let file = paths.file.display().to_string();
    let line = log_until(|line| line.contains("[network]") && line.contains(&file)).await;
    assert!(line.contains("redémarrage"), "{line}");
    let other = Client::new()
        .connect(server.local_addr(), "autre", None)
        .await
        .expect("toujours à l'écoute sur le même port");
    drop(other);
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), edited);
    server.shutdown().await;
}

/// Un client crée un canal pendant que le fichier est invalide : une fois
/// le fichier corrigé, ses changements sont appliqués et le canal du client
/// reste, réécrit dans le fichier.
#[tokio::test]
async fn a_client_change_made_while_the_file_was_invalid_survives() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    paths.write(&synced_file(&admin, "").replace("max_users = 20", "max_users = zéro"));
    tokio::time::sleep(SETTLE).await;
    let name = ChannelName::new("du client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    layout_until(&mut chief, |channels| {
        names(channels).contains(&"du client")
    })
    .await;
    let fixed = synced_file(&admin, "").replace("name = \"accueil\"", "name = \"corrigé\"");
    paths.write(&fixed);
    let channels = layout_until(&mut chief, |channels| names(channels).contains(&"corrigé")).await;
    assert_eq!(names(&channels), ["corrigé", "du client"]);
    let text = paths.file_until(|text| text.contains("du client")).await;
    assert!(text.contains("name = \"corrigé\""), "{text}");
    server.shutdown().await;
}

/// F119 : le droit de partager réglé depuis un client est réécrit dans le
/// fichier, commentaires gardés ; réglé dans le fichier, il est appliqué à
/// chaud. Le champ `share` survit à une réécriture pour une autre raison.
#[tokio::test]
async fn the_share_right_follows_between_the_file_and_the_clients() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, &channel_block(None, "salon", "voice")));
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    paths.file_until(|text| text.contains("id = 1")).await;
    let salon = ChannelId::new(1).unwrap();
    chief
        .set_channel_share(salon, SharePolicy::Admins)
        .await
        .unwrap();
    let text = paths
        .file_until(|text| text.contains("share = \"admins\""))
        .await;
    assert!(text.contains("# Le canal salon."), "{text}");
    let name = ChannelName::new("autre").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    let text = paths.file_until(|text| text.contains("autre")).await;
    assert!(text.contains("share = \"admins\""), "share perdu :\n{text}");

    paths.write(&text.replace("share = \"admins\"", "share = \"nobody\""));
    let shared = |channels: &[disvoice_protocol::ChannelInfo]| {
        channels.iter().any(|channel| {
            matches!(
                channel.kind,
                ChannelKind::Voice {
                    share: SharePolicy::Nobody,
                    ..
                }
            )
        })
    };
    layout_until(&mut chief, shared).await;
    server.shutdown().await;
}
