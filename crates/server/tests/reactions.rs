//! Réactions contre un vrai serveur (F206 à F210) : ajouter, retirer,
//! ajouter deux fois ; limite de 5 emojis, teintes, place rendue ; deux
//! sixièmes en même temps ; retrait pour tous par un admin ; qui a réagi.
//! Droits, diffusions filtrées et historique : `reaction_rights.rs`.

mod common;
mod policy_common;
mod reaction_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ClientMessage, ErrorCode, MAX_REACTORS, ReactionChange, ServerMessage};
use policy_common::{ask, channel_named, collect_until, post};
use reaction_common::{
    CHANNELS, changed, emoji, latest_page, next_change, pastilles, react, reactors, unreact,
};
use support::wait_for;

const ADDED: ReactionChange = ReactionChange::Added;
const REMOVED: ReactionChange = ReactionChange::Removed;

/// F207 : chacun reçoit la réaction, auteur compris ; ajouter deux fois ou
/// retirer une réaction absente est accepté sans rien diffuser.
#[tokio::test]
async fn add_remove_and_add_twice() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let (alice_id, bob_id) = (alice.welcome().user_id, bob.welcome().user_id);
    let general = channel_named(&alice, "général");
    let message = post(&mut alice, general, "salut").await;

    assert_eq!(ask(&mut alice, react(message.id, "👍")).await.0, Ok(()));
    let first = changed(&message, "👍", alice_id, ADDED, 1);
    assert_eq!(next_change(&mut bob).await, first);
    assert_eq!(next_change(&mut alice).await, first);
    // Deux fois : sans effet, rien n'est diffusé avant la réaction de bob.
    assert_eq!(ask(&mut alice, react(message.id, "👍")).await.0, Ok(()));
    assert_eq!(ask(&mut bob, react(message.id, "👍")).await.0, Ok(()));
    let second = changed(&message, "👍", bob_id, ADDED, 2);
    assert_eq!(next_change(&mut alice).await, second);

    assert_eq!(ask(&mut alice, unreact(message.id, "👍")).await.0, Ok(()));
    let removed = changed(&message, "👍", alice_id, REMOVED, 1);
    assert_eq!(next_change(&mut alice).await, removed);
    assert_eq!(ask(&mut alice, unreact(message.id, "👍")).await.0, Ok(()));
    assert_eq!(ask(&mut bob, unreact(message.id, "👍")).await.0, Ok(()));
    // La pastille disparaît : 0.
    let gone = changed(&message, "👍", bob_id, REMOVED, 0);
    assert_eq!(next_change(&mut alice).await, gone);
    let (_, reactions) = latest_page(&mut alice, general).await;
    assert!(reactions.is_empty(), "{reactions:?}");
    server.shutdown().await;
}

/// F209 : le 5ᵉ emoji passe, le 6ᵉ est refusé ; un emoji porté passe à 5 ;
/// deux teintes du même emoji prennent deux places ; une place revient
/// quand un emoji n'a plus personne.
#[tokio::test]
async fn five_different_emojis_at_most() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let general = channel_named(&alice, "général");
    let id = post(&mut alice, general, "vote").await.id;
    for text in ["👍", "👍🏽", "😀", "🔥"] {
        assert_eq!(ask(&mut alice, react(id, text)).await.0, Ok(()), "{text}");
    }
    assert_eq!(ask(&mut bob, react(id, "👀")).await.0, Ok(()));
    let limit = Err(ErrorCode::ReactionLimitReached);
    assert_eq!(ask(&mut bob, react(id, "🚀")).await.0, limit);
    assert_eq!(ask(&mut bob, react(id, "👍🏽")).await.0, Ok(()));
    let (_, reactions) = latest_page(&mut bob, general).await;
    let shown: Vec<String> = pastilles(&reactions, id)
        .into_iter()
        .map(|(text, ..)| text)
        .collect();
    assert_eq!(shown, ["👍", "👍🏽", "😀", "🔥", "👀"]);
    // 🔥 n'a plus personne : sa place revient.
    assert_eq!(ask(&mut alice, unreact(id, "🔥")).await.0, Ok(()));
    assert_eq!(ask(&mut bob, react(id, "🚀")).await.0, Ok(()));
    assert_eq!(ask(&mut alice, react(id, "🔥")).await.0, limit);
    server.shutdown().await;
}

/// F209 : deux nouveaux emojis envoyés en même temps sur un message qui en
/// porte 4 : un seul passe, l'autre serait le sixième.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_concurrent_sixths_let_only_one_through() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    let general = channel_named(&alice, "général");
    for round in 0..5 {
        let id = post(&mut alice, general, &format!("tour {round}")).await.id;
        for text in ["👍", "😀", "🔥", "👀"] {
            assert_eq!(ask(&mut alice, react(id, text)).await.0, Ok(()));
        }
        let (by_bob, by_carol) = tokio::join!(
            ask(&mut bob, react(id, "🚀")),
            ask(&mut carol, react(id, "🎉"))
        );
        let mut answers = [by_bob.0, by_carol.0];
        answers.sort_by_key(|answer| answer.is_err());
        assert_eq!(
            answers,
            [Ok(()), Err(ErrorCode::ReactionLimitReached)],
            "tour {round}"
        );
        let (_, reactions) = latest_page(&mut alice, general).await;
        assert_eq!(pastilles(&reactions, id).len(), 5, "tour {round}");
    }
    server.shutdown().await;
}

/// F210 : un admin retire un emoji pour tous (`reaction_cleared`) ; un
/// membre est refusé ; un emoji absent est sans effet.
#[tokio::test]
async fn admins_clear_an_emoji_for_everyone() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let general = channel_named(&alice, "général");
    let id = post(&mut alice, general, "à nettoyer").await.id;
    assert_eq!(ask(&mut alice, react(id, "👍")).await.0, Ok(()));
    for text in ["👍", "🎉"] {
        assert_eq!(ask(&mut bob, react(id, text)).await.0, Ok(()));
    }
    let clear = |text| ClientMessage::ClearReaction {
        message_id: id,
        emoji: emoji(text),
    };
    assert_eq!(
        ask(&mut bob, clear("👍")).await.0,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(ask(&mut chief, clear("👍")).await.0, Ok(()));
    let cleared = ServerMessage::ReactionCleared {
        channel_id: general,
        message_id: id,
        emoji: emoji("👍"),
    };
    for session in [&mut alice, &mut bob] {
        let seen = wait_for(session, |message| {
            matches!(message, ServerMessage::ReactionCleared { .. })
        })
        .await;
        assert_eq!(seen, cleared);
    }
    assert_eq!(reactors(&mut alice, id, "👍").await, (Vec::new(), 0));
    assert_eq!(reactors(&mut alice, id, "🎉").await.1, 1);
    // Plus personne sous 👍 : sans effet, rien n'est diffusé.
    assert_eq!(ask(&mut chief, clear("👍")).await.0, Ok(()));
    post(&mut chief, general, "témoin").await;
    let received = collect_until(&mut bob, policy_common::created_text("témoin")).await;
    let again = |message: &ServerMessage| matches!(message, ServerMessage::ReactionCleared { .. });
    assert!(!received.iter().any(again), "{received:?}");
    server.shutdown().await;
}

/// F208 : 3 personnes, dans l'ordre ; 50 personnes, toutes rendues ; 51
/// personnes, 50 rendues et 51 au total ; emoji absent, liste vide et 0. Canal à l'historique complet :
/// les personnes arrivées après le message le lisent.
#[tokio::test]
async fn reactors_are_the_first_fifty() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let full = channel_named(&alice, "complet");
    let id = post(&mut alice, full, "populaire").await.id;
    let mut people = Vec::new();
    for n in 0..=MAX_REACTORS {
        let mut someone = Client::new()
            .connect(address, &format!("u{n}"), None)
            .await
            .unwrap();
        assert_eq!(ask(&mut someone, react(id, "👍")).await.0, Ok(()));
        people.push(someone.welcome().user_id);
        someone.close().await.unwrap();
        if n == 2 {
            let (three, total) = reactors(&mut alice, id, "👍").await;
            let ids: Vec<_> = three.iter().map(|reactor| reactor.user_id).collect();
            assert_eq!((ids, total), (people.clone(), 3));
            assert_eq!(three[0].nickname.as_str(), "u0");
        }
        if n + 1 == MAX_REACTORS {
            // Juste à la limite : tous rendus.
            let (all, total) = reactors(&mut alice, id, "👍").await;
            assert_eq!((all.len(), total), (MAX_REACTORS, 50));
        }
    }
    let (fifty, total) = reactors(&mut alice, id, "👍").await;
    let ids: Vec<_> = fifty.iter().map(|reactor| reactor.user_id).collect();
    assert_eq!((ids.as_slice(), total), (&people[..MAX_REACTORS], 51));
    assert_eq!(reactors(&mut alice, id, "🎉").await, (Vec::new(), 0));
    server.shutdown().await;
}
