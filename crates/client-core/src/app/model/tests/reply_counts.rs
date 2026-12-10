//! Réponses comptées (F215, F216 ; F153, F168 à F171, F174, F177, F180
//! étendues) : chiffres et cartes de l'accueil, « On parle de vous »,
//! accueil calme, panneau des salons, tri « Activité » de « Vos
//! serveurs », et la case « Me prévenir quand on répond à mes messages »
//! qui les retire, surlignage et son compris.

use disvoice_protocol::{
    ChatMessage, MentionSet, MentionedUsers, MessageBody, Role, ServerMessage, UnreadCount,
};

use super::home::{busy, figures, home, set_unread, unread};
use super::library::library;
use super::pins::{SERVER, opened, shown};
use super::replies::{created, reply};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, message, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::ReplyNotice;
use crate::app::view::{AppearanceView, ExcerptLook, HomePage, ModalView, SettingsView};
use crate::audio::CueKind;
use crate::servers::ServerId;

/// Non-lus de `channel_id` dont `replies` répondent à mes messages.
fn replies(channel_id: u64, count: u64, replies: u64) -> UnreadCount {
    UnreadCount {
        replies,
        ..unread(channel_id, count, 0, 0)
    }
}

/// Deux serveurs : « Un » (affiché sur « annonces ») a 2 réponses à mes
/// messages non lues dans « discussion », « Deux » 3 non-lus ordinaires.
fn two_servers() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![replies(DISCUSSION, 2, 2)]);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 3, 0, 0)]);
    harness
}

/// Clic sur la case de l'onglet « Apparence », la page de réglages
/// refermée ensuite ; rend le réglage enregistré.
fn toggle_notice(harness: &mut Harness) -> ReplyNotice {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let tab = appearance_tab(harness);
    let commands = harness.intent(tab.reply_notice.intent);
    harness.intent(Intent::Cancel);
    match commands.as_slice() {
        [Command::SaveInterface(prefs)] => prefs.reply_notice,
        other => panic!("réglages d'interface enregistrés attendus, reçu {other:?}"),
    }
}

fn appearance_tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => view,
            other => panic!("onglet apparence attendu, reçu {other:?}"),
        },
        other => panic!("page de réglages attendue, reçu {other:?}"),
    }
}

/// Pastille des mentions de « discussion » dans le panneau des salons du
/// serveur affiché (F180).
fn discussion_badge(harness: &Harness) -> Option<String> {
    harness
        .server_view()
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.id == channel(DISCUSSION))
        .and_then(|item| item.mentions.clone())
}

/// Le son des mentions est-il parmi les effets ?
fn cued(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::Cue(CueKind::Mention)))
}

fn unfiled_names(harness: &mut Harness) -> Vec<String> {
    harness.intent(Intent::OpenServers);
    library(harness)
        .unfiled
        .into_iter()
        .map(|card| card.name)
        .collect()
}

/// F168, F169, F170, F177, F180 : des réponses non lues comptent avec les
/// mentions personnelles partout : chiffre, cartes, « On parle de vous »,
/// panneau des salons, tri « Activité ». Case décochée, plus du tout.
#[test]
fn replies_count_as_mentions_until_the_box_is_unchecked() {
    let mut harness = two_servers();
    assert_eq!(discussion_badge(&harness).as_deref(), Some("2"));
    harness.intent(Intent::OpenHome);
    let page = busy(&harness);
    assert_eq!(figures(&page), [5, 2, 0, 2, 2]);
    let cards: Vec<&str> = page.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(
        cards,
        ["Un", "Deux"],
        "les réponses passent avant les non-lus"
    );
    assert_eq!(page.cards[0].mentions.as_deref(), Some("2"));
    assert_eq!(page.mentions.len(), 1);
    assert_eq!(page.mentions[0].place, "Un · #discussion");
    assert_eq!(unfiled_names(&mut harness), ["Un", "Deux"]);
    assert!(library(&harness).unfiled[0].mentioned);

    assert_eq!(toggle_notice(&mut harness), ReplyNotice::Off);
    assert_eq!(unfiled_names(&mut harness), ["Deux", "Un"]);
    assert!(!library(&harness).unfiled[1].mentioned);
    harness.intent(Intent::SelectServer(ServerId(1)));
    assert_eq!(discussion_badge(&harness), None);
    assert_eq!(toggle_notice(&mut harness), ReplyNotice::On);
    assert_eq!(discussion_badge(&harness).as_deref(), Some("2"));
}

/// F171 : une réponse non lue empêche l'accueil calme, sauf case
/// décochée.
#[test]
fn an_unread_reply_breaks_the_calm_unless_unchecked() {
    let mut harness = two_servers();
    harness.intent(Intent::OpenHome);
    assert!(matches!(home(&harness).page, HomePage::Busy(_)));
    toggle_notice(&mut harness);
    harness.intent(Intent::OpenHome);
    assert!(matches!(home(&harness).page, HomePage::Calm(_)));
}

/// F215, F216 : case décochée, une réponse n'est ni surlignée, ni
/// comptée, ni annoncée par un son ; une réponse qui me mentionne aussi
/// reste une mention, comptée une fois.
#[test]
fn unchecked_replies_are_plain_messages_but_mentions_stay() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    toggle_notice(&mut harness);
    let plain = created(&mut harness, reply(202, BOB, 201, ME, "message 201"));
    assert!(!cued(&plain));
    let mentioning = ChatMessage {
        mentions: MentionSet::Users {
            users: MentionedUsers::new(vec![user(ME)]).unwrap(),
        },
        body: MessageBody::new("@alice regarde").unwrap(),
        ..reply(203, BOB, 201, ME, "message 201")
    };
    let both = created(&mut harness, mentioning);
    assert!(cued(&both));
    let state = &harness.states.servers[&SERVER];
    assert_eq!(state.unread_personal_mentions(channel(ANNONCES)), 1);
    assert_eq!(state.unread_replies(channel(ANNONCES)), 1, "comptée à part");
    harness.intent(Intent::OpenHome);
    assert_eq!(figures(&busy(&harness))[1], 1, "la mention, une fois");
    harness.intent(Intent::SelectServer(SERVER));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert!(!shown(&harness, 202).mentions_me);
    assert!(shown(&harness, 203).mentions_me);
    toggle_notice(&mut harness);
    assert!(
        shown(&harness, 202).mentions_me,
        "recochée, elle est surlignée"
    );
}

/// F215 : une réponse qui me mentionne aussi n'est comptée qu'une fois,
/// case cochée comme décochée (le serveur ne la met pas dans `replies`).
#[test]
fn a_reply_that_mentions_me_is_counted_once() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let mentioning = ChatMessage {
        mentions: MentionSet::Users {
            users: MentionedUsers::new(vec![user(ME)]).unwrap(),
        },
        ..reply(202, BOB, 201, ME, "message 201")
    };
    created(&mut harness, mentioning);
    harness.intent(Intent::OpenHome);
    assert_eq!(figures(&busy(&harness))[1], 1);
    assert_eq!(busy(&harness).mentions[0].count, "1");
}

/// F170, F193 : le texte de « On parle de vous » est un extrait, spoiler
/// masqué comme dans le fil ; une réponse reçue depuis le lancement y montre le sien.
#[test]
fn the_home_mention_text_is_an_excerpt_with_hidden_spoilers() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let secret = ChatMessage {
        body: MessageBody::new("**fin** du film :\n||il meurt 😱||").unwrap(),
        ..reply(202, BOB, 201, ME, "message 201")
    };
    created(&mut harness, secret);
    harness.intent(Intent::OpenHome);
    let entry = busy(&harness).mentions.remove(0);
    let text = entry
        .message
        .expect("réponse reçue pendant la session")
        .text;
    let whole: String = text.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(whole, "fin du film : xx xxxxx x");
    let hidden: Vec<&str> = text
        .iter()
        .filter(|part| part.look == ExcerptLook::Spoiler)
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(hidden, ["xx xxxxx x"], "ni le texte ni l'emoji");
}

/// F215, F35 : lire le canal solde les réponses, comme les mentions ;
/// la pastille du panneau des salons part avec elles.
#[test]
fn reading_the_channel_clears_the_replies() {
    let mut harness = two_servers();
    harness.intent(Intent::SelectServer(ServerId(1)));
    assert_eq!(discussion_badge(&harness).as_deref(), Some("2"));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.message(
        ServerId(1),
        ServerMessage::History {
            channel_id: channel(DISCUSSION),
            messages: vec![message(20, DISCUSSION, BOB)],
            older: disvoice_protocol::HistoryState::Complete,
            newer: disvoice_protocol::HistoryState::Complete,
            reactions: Vec::new(),
        },
    );
    assert_eq!(discussion_badge(&harness), None);
}

/// F215 : à la reconnexion ou au rafraîchissement de la vue, le compteur
/// des réponses reprend la valeur du serveur, sans s'ajouter à celui de
/// la session.
#[test]
fn the_server_count_replaces_the_session_count() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    created(&mut harness, reply(202, BOB, 201, ME, "message 201"));
    let count =
        |harness: &Harness| harness.states.servers[&SERVER].unread_replies(channel(ANNONCES));
    assert_eq!(count(&harness), 1);
    let mut snapshot = super::welcome("Un", Role::Member).server;
    snapshot.unread = vec![replies(ANNONCES, 3, 3)];
    harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(count(&harness), 3);
    set_unread(&mut harness, 1, "Un", vec![replies(ANNONCES, 2, 2)]);
    assert_eq!(count(&harness), 2);
}

/// F153 étendue : une carte de l'accueil ouvre le canal où l'on me
/// répond, avant un canal plus actif sans réponse.
#[test]
fn a_card_opens_the_channel_with_a_reply() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(
        &mut harness,
        2,
        "Deux",
        vec![unread(ANNONCES, 15, 0, 0), replies(SALON, 1, 1)],
    );
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::OpenHomeCard(ServerId(2)));
    let opened = super::history_request(&commands).map(|(channel, _)| channel.get());
    assert_eq!(opened, Some(SALON));
}
