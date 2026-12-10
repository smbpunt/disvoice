//! Recherche contre un vrai serveur (F220 à F222, F224) : règle de
//! correspondance (casse, accents, préfixe, plusieurs mots, mot d'un
//! caractère, signes de mise en forme), « ce canal » et « tout le
//! serveur », message modifié ou supprimé, canal supprimé, pages de 25
//! bornées en octets et leur suite, recherche sans mot. Droits et migration : `search_rights.rs`,
//! `search_migration.rs`.

mod common;
mod policy_common;
mod reaction_common;
mod search_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ErrorCode, HistoryState, MAX_MESSAGE_CHARS, MessageBody, MessageId, SEARCH_PAGE_SIZE,
};
use policy_common::{channel_named, collect_until, post};
use reaction_common::CHANNELS;
use search_common::{SERVER, bodies, channel, first_page, ids, search};

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

/// Textes trouvés par `text` dans tout le serveur.
async fn found(connection: &mut Connection, text: &str) -> Vec<String> {
    let (messages, _) = first_page(connection, SERVER, text).await;
    bodies(&messages).into_iter().map(str::to_owned).collect()
}

/// F221 : casse et accents ignorés, début de mot, tous les mots dans
/// n'importe quel ordre, mots d'un caractère ignorés, signes de mise en
/// forme ni cherchés ni gênants.
#[tokio::test]
async fn the_matching_rule_is_that_of_f221() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let full = channel_named(&alice, "complet");
    for text in [
        "L'ÉTÉ sera chaud",
        "Un **épinglé** important",
        "achat de pain",
        "chat et chien",
        "Réunion à 10h, au café",
    ] {
        post(&mut alice, full, text).await;
    }
    assert_eq!(found(&mut alice, "ete").await, ["L'ÉTÉ sera chaud"]);
    assert_eq!(found(&mut alice, "Été").await, ["L'ÉTÉ sera chaud"]);
    assert_eq!(
        found(&mut alice, "épingl").await,
        ["Un **épinglé** important"]
    );
    assert_eq!(
        found(&mut alice, "**EPINGLE**").await,
        ["Un **épinglé** important"]
    );
    // Début de mot : « chat » ne trouve pas « achat ».
    assert_eq!(found(&mut alice, "chat").await, ["chat et chien"]);
    assert_eq!(
        found(&mut alice, "CAFÉ réunion").await,
        ["Réunion à 10h, au café"]
    );
    assert_eq!(found(&mut alice, "café chien").await, Vec::<String>::new());
    // « a » et « x » sont ignorés : reste « chien ».
    assert_eq!(found(&mut alice, "a chien x").await, ["chat et chien"]);
    assert_eq!(found(&mut alice, "10h").await, ["Réunion à 10h, au café"]);
    server.shutdown().await;
}

/// F220 : « ce canal » ne cherche que dans le canal visé, « tout le
/// serveur » dans tous ceux qu'on lit ; canal inconnu : `not_found`. La
/// recherche ne diffuse rien.
#[tokio::test]
async fn channel_and_server_scopes() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let (general, other) = (
        channel_named(&alice, "général"),
        channel_named(&alice, "autre"),
    );
    let here = post(&mut alice, general, "bonjour ici").await.id;
    let there = post(&mut alice, other, "bonjour là-bas").await.id;
    let (messages, state) = first_page(&mut bob, channel(general), "bonjour").await;
    assert_eq!((ids(&messages), state), (vec![here], DONE));
    let (messages, _) = first_page(&mut bob, SERVER, "bonjour").await;
    assert_eq!(ids(&messages), [there, here]);
    let unknown = channel(ChannelId::new(999).unwrap());
    let refused = search(&mut bob, unknown, "bonjour", None).await;
    assert_eq!(refused, Err(ErrorCode::NotFound));
    // Alice ne reçoit rien des recherches de bob.
    post(&mut bob, general, "témoin").await;
    let received = collect_until(&mut alice, policy_common::created_text("témoin")).await;
    assert_eq!(received.len(), 1, "{received:?}");
    server.shutdown().await;
}

/// F224 : un message modifié se trouve par son nouveau texte et plus par
/// l'ancien ; supprimé, il n'est plus rendu.
#[tokio::test]
async fn edited_and_deleted_messages() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let id = post(&mut alice, general, "brouillon initial").await.id;
    let kept = post(&mut alice, general, "version gardée").await.id;
    let body = MessageBody::new("version finale").unwrap();
    alice.edit_message(id, body.clone()).await.unwrap();
    assert!(found(&mut alice, "brouillon").await.is_empty());
    let (messages, _) = first_page(&mut alice, SERVER, "finale").await;
    assert_eq!(ids(&messages), [id]);
    assert_eq!(messages[0].body, body);
    assert!(messages[0].edited_at.is_some());
    assert_eq!(
        ids(&first_page(&mut alice, SERVER, "version").await.0),
        [kept, id]
    );
    alice.delete_message(id).await.unwrap();
    assert!(found(&mut alice, "finale").await.is_empty());
    assert_eq!(found(&mut alice, "version").await, ["version gardée"]);
    server.shutdown().await;
}

/// Envoie `count` messages numérotés contenant `word` ; rend leurs
/// identifiants, du plus ancien au plus récent.
async fn post_many(
    connection: &mut Connection,
    channel: ChannelId,
    word: &str,
    count: usize,
) -> Vec<MessageId> {
    let mut sent = Vec::new();
    for n in 0..count {
        sent.push(post(connection, channel, &format!("{word} {n}")).await.id);
    }
    sent
}

/// F222 : pages de 25, du plus récent au plus ancien, la suite par
/// `before` ; une page coupée en octets garde les plus récents et dit
/// qu'il en reste.
#[tokio::test]
async fn results_come_in_pages() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let (general, other) = (
        channel_named(&alice, "général"),
        channel_named(&alice, "autre"),
    );
    let mut sent = post_many(&mut alice, general, "page", 30).await;
    sent.extend(post_many(&mut alice, other, "page", 30).await);
    let mut seen = Vec::new();
    let mut states = Vec::new();
    let mut before = None;
    for _ in 0..3 {
        let (messages, state) = search(&mut alice, SERVER, "page", before).await.unwrap();
        before = messages.last().map(|message| message.id);
        seen.extend(ids(&messages));
        states.push((messages.len(), state));
    }
    let expected = [
        (SEARCH_PAGE_SIZE, MORE),
        (SEARCH_PAGE_SIZE, MORE),
        (10, DONE),
    ];
    assert_eq!(states, expected);
    sent.reverse();
    assert_eq!(seen, sent);
    // 25 messages de 2 000 caractères ne tiennent pas dans une trame.
    let long = format!("long {}", "x".repeat(MAX_MESSAGE_CHARS - 5));
    for _ in 0..SEARCH_PAGE_SIZE {
        alice
            .send_message(general, MessageBody::new(long.as_str()).unwrap())
            .await
            .unwrap();
    }
    let (messages, state) = first_page(&mut alice, SERVER, "long").await;
    assert!(messages.len() < SEARCH_PAGE_SIZE, "{}", messages.len());
    assert_eq!(state, MORE);
    server.shutdown().await;
}

/// `before` n'est qu'une borne : un message supprimé entre deux pages, ou
/// un identifiant qui n'existe pas encore, ne bloque pas la suite.
#[tokio::test]
async fn before_is_only_a_bound() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let sent = post_many(&mut alice, general, "borne", 3).await;
    alice.delete_message(sent[1]).await.unwrap();
    let (messages, state) = search(&mut alice, SERVER, "borne", Some(sent[1]))
        .await
        .unwrap();
    assert_eq!((ids(&messages), state), (vec![sent[0]], DONE));
    let beyond = MessageId::new(sent[2].get() + 1_000).unwrap();
    let (messages, state) = search(&mut alice, SERVER, "borne", Some(beyond))
        .await
        .unwrap();
    assert_eq!((ids(&messages), state), (vec![sent[2], sent[0]], DONE));
    server.shutdown().await;
}

/// F221 : une recherche sans mot de deux caractères rend une page vide et
/// complète, pas une erreur ; elle ne marque rien comme lu.
#[tokio::test]
async fn a_query_without_usable_words_gets_an_empty_page() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let bob = Client::new();
    let mut bob_session = bob.connect(address, "bob", None).await.unwrap();
    let general = channel_named(&alice, "général");
    post(&mut alice, general, "a b c 🎉 !").await;
    for text in ["a", "a b 🎉", "!!! ?", "**", "é"] {
        let page = first_page(&mut bob_session, SERVER, text).await;
        assert_eq!(page, (Vec::new(), DONE), "{text}");
    }
    first_page(&mut bob_session, SERVER, "ab").await;
    bob_session.close().await.unwrap();
    let again = bob.connect(address, "bob", None).await.unwrap();
    let unread = &again.welcome().server.unread;
    let in_general = unread.iter().find(|count| count.channel_id == general);
    assert_eq!(in_general.map(|count| count.count), Some(1));
    server.shutdown().await;
}

/// F222 : la suite d'une page coupée en octets reprend par `before`, sans
/// saut ni doublon, jusqu'à `complete`.
#[tokio::test]
async fn pages_cut_in_bytes_resume_without_gap() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let mut sent = Vec::new();
    for n in 0..50 {
        let filler = match n % 3 {
            0 => "court".to_owned(),
            // Lettres de deux octets : environ 3 000 octets par message.
            _ => "é ".repeat((MAX_MESSAGE_CHARS - 10) / 2),
        };
        let text = format!("long {n} {filler}");
        sent.push(post(&mut alice, general, &text).await.id);
    }
    let (mut seen, mut before, mut cuts) = (Vec::new(), None, 0);
    loop {
        let (messages, state) = search(&mut alice, SERVER, "long", before).await.unwrap();
        assert!(!messages.is_empty());
        if state == MORE && messages.len() < SEARCH_PAGE_SIZE {
            cuts += 1;
        }
        before = messages.last().map(|message| message.id);
        seen.extend(ids(&messages));
        if state == DONE {
            break;
        }
    }
    assert!(cuts >= 2, "{cuts} pages coupées en octets");
    sent.reverse();
    assert_eq!(seen, sent);
    server.shutdown().await;
}

/// F224 : les messages d'un canal supprimé ne ressortent plus, et l'index
/// ne garde aucune de leurs lignes.
#[tokio::test]
async fn a_deleted_channel_leaves_no_result() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let (general, other) = (
        channel_named(&chief, "général"),
        channel_named(&chief, "autre"),
    );
    let kept = post(&mut chief, general, "tempête ici").await.id;
    for n in 0..5 {
        post(&mut chief, other, &format!("tempête là-bas {n}")).await;
    }
    assert_eq!(first_page(&mut chief, SERVER, "tempete").await.0.len(), 6);
    chief.delete_channel(other).await.unwrap();
    let (messages, state) = first_page(&mut chief, SERVER, "tempete").await;
    assert_eq!((ids(&messages), state), (vec![kept], DONE));
    server.shutdown().await;
    let base = rusqlite::Connection::open(data.path().join("disvoice.sqlite")).unwrap();
    let rows: i64 = base
        .query_row(
            "SELECT count(*) FROM message_words WHERE message_words MATCH '\"tempete\"*'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 1, "lignes d'index restantes");
}
