//! Migration 0008 contre un vrai serveur : une base en version 7 peuplée
//! de messages est indexée au démarrage ; ses messages se trouvent, et
//! l'index suit ensuite les envois, modifications et suppressions.

mod common;
mod policy_common;
mod reaction_common;
mod search_common;
mod support;

use std::path::Path;

use common::{Client, config, start_server};
use policy_common::{channel_named, post};
use reaction_common::CHANNELS;
use rusqlite::{Connection, params};
use search_common::{SERVER, bodies, first_page};

/// Fichier de la base dans le dossier de données du serveur.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Ramène la base à la version 7 (avant l'index de recherche) et y écrit
/// des messages sans passer par le serveur, comme une base de la V1.5 en
/// cours avant T64.
fn downgrade_and_fill(data: &Path, author: i64, channel: i64, bodies: &[&str]) {
    let connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    connection
        .execute_batch(
            "DROP TRIGGER message_words_after_delete;
             DROP TABLE message_words;
             PRAGMA user_version = 7;",
        )
        .unwrap();
    for body in bodies {
        connection
            .execute(
                "INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (?1, ?2, ?3, 0)",
                params![channel, author, body],
            )
            .unwrap();
    }
}

/// Les messages d'une base 0007 se trouvent après la migration ; l'index
/// est ensuite tenu à jour (envoi, modification, suppression).
#[tokio::test]
async fn a_database_migrated_from_0007_is_searchable() {
    let data = tempfile::tempdir().unwrap();
    let alice = Client::new();
    let server = start_server(config(CHANNELS), data.path()).await;
    let session = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let full = channel_named(&session, "complet");
    let author = i64::try_from(session.welcome().user_id.get()).unwrap();
    session.close().await.unwrap();
    server.shutdown().await;
    let existing = ["Été passé au café", "Réunion de rentrée", "🎉 !"];
    let channel = i64::try_from(full.get()).unwrap();
    downgrade_and_fill(data.path(), author, channel, &existing);

    let server = start_server(config(CHANNELS), data.path()).await;
    let mut session = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let (messages, _) = first_page(&mut session, SERVER, "ete cafe").await;
    assert_eq!(bodies(&messages), ["Été passé au café"]);
    let (messages, _) = first_page(&mut session, SERVER, "RENTR").await;
    assert_eq!(bodies(&messages), ["Réunion de rentrée"]);
    let old = messages[0].id;
    let fresh = post(&mut session, full, "rentrée suivante").await.id;
    let (messages, _) = first_page(&mut session, SERVER, "rentree").await;
    assert_eq!(
        bodies(&messages),
        ["rentrée suivante", "Réunion de rentrée"]
    );
    session.delete_message(old).await.unwrap();
    let body = disvoice_protocol::MessageBody::new("autre chose").unwrap();
    session.edit_message(fresh, body).await.unwrap();
    assert!(
        first_page(&mut session, SERVER, "rentree")
            .await
            .0
            .is_empty()
    );
    server.shutdown().await;
}
