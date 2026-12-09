//! Accueil (F150 à F153, F167 à F169) : lancement sur l'accueil,
//! « ← Accueil », chiffres des serveurs connectés seuls, cartes et clic
//! sur une carte, « Rejoindre ».

use disvoice_protocol::{HistoryState, Role, ServerMessage, UnreadCount};

use super::{
    ANNONCES, BOB, DISCUSSION, Harness, SALON, channel, history_request, message, saved, welcome,
};
use crate::app::Monogram;
use crate::app::command::{Command, Origin};
use crate::app::intent::Intent;
use crate::app::view::{
    BusyHomeView, CardVoiceView, HomeCardView, HomeFigure, HomePage, HomeView, MainView,
};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Non-lus d'un canal : total, mentions personnelles, mentions `@tous`.
pub(super) fn unread(channel_id: u64, count: u64, personal: u64, everyone: u64) -> UnreadCount {
    UnreadCount {
        channel_id: channel(channel_id),
        count,
        mentions: personal,
        everyone_mentions: everyone,
        replies: 0,
    }
}

/// Remplace les non-lus d'un serveur connecté, comme une resynchronisation.
pub(super) fn set_unread(harness: &mut Harness, id: u32, name: &str, counts: Vec<UnreadCount>) {
    let mut welcome = welcome(name, Role::Member);
    welcome.server.unread = counts;
    resync(harness, id, &welcome);
}

/// Mêmes non-lus, personne en vocal sur ce serveur.
fn set_unread_without_voice(harness: &mut Harness, id: u32, name: &str, counts: Vec<UnreadCount>) {
    let mut welcome = welcome(name, Role::Member);
    welcome.server.unread = counts;
    welcome.server.voice_states.clear();
    resync(harness, id, &welcome);
}

fn resync(harness: &mut Harness, id: u32, welcome: &crate::connection::Welcome) {
    harness
        .states
        .servers
        .insert(ServerId(id), ServerState::from_welcome(welcome));
}

pub(super) fn home(harness: &Harness) -> HomeView {
    match harness.view().main {
        MainView::Home(home) => home,
        other => panic!("accueil attendu, reçu {other:?}"),
    }
}

/// Accueil ordinaire.
pub(super) fn busy(harness: &Harness) -> BusyHomeView {
    match home(harness).page {
        HomePage::Busy(busy) => busy,
        HomePage::Calm(calm) => panic!("accueil ordinaire attendu, reçu {calm:?}"),
    }
}

/// Valeurs des cinq chiffres, dans l'ordre affiché.
pub(super) fn figures(busy: &BusyHomeView) -> Vec<u64> {
    busy.figures.iter().map(|figure| figure.value).collect()
}

fn card_names(busy: &BusyHomeView) -> Vec<&str> {
    busy.cards.iter().map(|card| card.name.as_str()).collect()
}

fn marked_read(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::MarkRead { .. }))
}

/// Canal ouvert : celui dont la première page d'historique est demandée.
fn opened(commands: &[Command]) -> Option<u64> {
    history_request(commands).map(|(channel, _)| channel.get())
}

/// F150 : au lancement, l'accueil est affiché, aucun serveur n'est
/// sélectionné, et rien n'est marqué comme lu.
#[test]
fn the_client_opens_on_home() {
    let mut harness = Harness::new();
    harness.model.saved.add(saved("a.example.org"));
    harness
        .model
        .server_added(saved("a.example.org"), Origin::Saved, Ok(ServerId(1)));
    harness.event(
        ServerId(1),
        ServerEventKind::Status(ConnectionStatus::Connected),
    );
    let mut busy_welcome = welcome("Un", Role::Member);
    busy_welcome.server.unread = vec![unread(DISCUSSION, 12, 0, 0)];
    harness
        .states
        .servers
        .insert(ServerId(1), ServerState::from_welcome(&busy_welcome));
    let commands = harness.event(ServerId(1), ServerEventKind::Synchronized);
    assert!(!marked_read(&commands), "{commands:?}");
    assert_eq!(history_request(&commands), None);
    assert_eq!(harness.model.selected(), None);
    // Les 12 non-lus de « discussion » restent à lire ; Bob est en vocal.
    assert_eq!(figures(&busy(&harness)), [12, 0, 0, 1, 1]);
}

/// F150, F165 : « ← Accueil » quitte le serveur affiché pour l'accueil.
#[test]
fn back_to_home_opens_home() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert!(matches!(harness.view().main, MainView::Server(_)));
    assert!(harness.intent(Intent::OpenHome).is_empty());
    assert!(matches!(harness.view().main, MainView::Home(_)));
    assert_eq!(harness.model.selected(), None);
    harness.intent(Intent::SelectServer(ServerId(1)));
    assert_eq!(harness.server_view().name, "Un");
}

/// F150, F172 : sans serveur, l'accueil est l'invitation à en ajouter un.
#[test]
fn home_without_server_invites_to_add_one() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().main, MainView::Empty);
    harness.intent(Intent::OpenHome);
    assert_eq!(harness.view().main, MainView::Empty);
}

/// F151, F168 : un serveur en reconnexion ou en connexion ne compte dans
/// aucun chiffre, seulement dans « injoignable(s) ».
#[test]
fn unreachable_servers_are_left_out_of_the_figures() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 20, 1, 0)]);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 30, 2, 1)]);
    harness.intent(Intent::OpenHome);
    assert_eq!(home(&harness).unreachable, None);
    assert_eq!(figures(&busy(&harness)), [50, 3, 1, 2, 2]);
    harness.event(
        ServerId(2),
        ServerEventKind::Status(ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: std::time::Duration::from_secs(1),
            cause: RetryCause::ServerFull,
        }),
    );
    let view = home(&harness);
    assert_eq!(
        view.unreachable.as_deref(),
        Some("1 serveur(s) injoignable(s)")
    );
    let page = busy(&harness);
    assert_eq!(figures(&page), [20, 1, 0, 1, 1]);
    assert_eq!(card_names(&page), ["Un"]);
}

/// F168 : les mentions de votre nom sont en corail quand il y en a, et
/// seulement alors.
#[test]
fn personal_mentions_are_highlighted_when_there_are_some() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 1, 0, 1)]);
    harness.intent(Intent::OpenHome);
    let alerts = |page: &BusyHomeView| -> Vec<HomeFigure> {
        page.figures
            .iter()
            .filter(|figure| figure.alert)
            .map(|figure| figure.figure)
            .collect()
    };
    assert_eq!(alerts(&busy(&harness)), []);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 1, 1, 0)]);
    assert_eq!(alerts(&busy(&harness)), [HomeFigure::PersonalMentions]);
}

/// F153, F169 : cartes triées par mentions personnelles, puis `@tous`,
/// puis non-lus, puis ordre de la liste ; contenu d'une carte.
#[test]
fn cards_are_ranked_and_show_their_figures() {
    let mut harness = Harness::new();
    for (id, name) in [(1, "Un"), (2, "Deux"), (3, "Trois"), (4, "Quatre")] {
        harness.connect(id, name, Role::Member);
    }
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 9, 0, 0)]);
    set_unread_without_voice(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 2, 0, 1)]);
    set_unread(&mut harness, 3, "Trois", vec![unread(DISCUSSION, 2, 0, 1)]);
    set_unread(&mut harness, 4, "Quatre", vec![unread(ANNONCES, 1, 1, 0)]);
    harness.intent(Intent::OpenHome);
    let page = busy(&harness);
    assert_eq!(figures(&page), [14, 1, 2, 4, 3]);
    assert_eq!(card_names(&page), ["Quatre", "Deux", "Trois", "Un"]);
    assert_eq!(
        page.cards[1],
        HomeCardView {
            server: ServerId(2),
            monogram: Monogram::of("Deux"),
            name: "Deux".to_owned(),
            online: "2 en ligne".to_owned(),
            unread: "2 non lus".to_owned(),
            mentions: Some("1".to_owned()),
            voice: None,
        }
    );
    // Bob est dans le salon des autres serveurs.
    assert_eq!(
        page.cards[0].voice,
        Some(CardVoiceView {
            channel: channel(SALON),
            text: "salon · 1 en vocal".to_owned(),
        })
    );
    assert_eq!(page.cards[0].unread, "1 non lu");
}

/// F153 : la carte ouvre le serveur sur son canal le plus actif ; une
/// fois lu, l'accueil le suit.
#[test]
fn a_card_opens_the_most_active_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(
        &mut harness,
        2,
        "Deux",
        vec![unread(ANNONCES, 15, 0, 0), unread(SALON, 1, 0, 1)],
    );
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::OpenHomeCard(ServerId(2)));
    assert_eq!(harness.server_view().id, ServerId(2));
    assert_eq!(opened(&commands), Some(SALON));
    let page = ServerMessage::History {
        channel_id: channel(SALON),
        messages: vec![message(40, SALON, BOB)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
    };
    assert!(marked_read(&harness.message(ServerId(2), page)));
    harness.intent(Intent::OpenHome);
    let deux = busy(&harness)
        .cards
        .into_iter()
        .find(|card| card.name == "Deux")
        .map(|card| (card.unread, card.mentions));
    assert_eq!(deux, Some(("15 non lus".to_owned(), None)));
}

/// F153 : à égalité, le premier canal dans l'ordre de la liste (hors
/// catégorie d'abord) est ouvert.
#[test]
fn a_card_breaks_channel_ties_by_list_order() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(
        &mut harness,
        2,
        "Deux",
        vec![unread(DISCUSSION, 3, 1, 0), unread(ANNONCES, 3, 1, 0)],
    );
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::OpenHomeCard(ServerId(2)));
    assert_eq!(opened(&commands), Some(ANNONCES));
    // Seule « discussion » a une mention `@tous` en plus : elle passe.
    set_unread(
        &mut harness,
        1,
        "Un",
        vec![unread(ANNONCES, 3, 1, 0), unread(DISCUSSION, 3, 1, 1)],
    );
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::OpenHomeCard(ServerId(1)));
    assert_eq!(opened(&commands), Some(DISCUSSION));
}

/// F152 : les pastilles de mention du canal et du serveur gardent leur
/// total ; la carte montre mentions personnelles et `@tous` ensemble.
#[test]
fn mention_pills_keep_the_total() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 4, 1, 2)]);
    assert_eq!(harness.view().servers[0].mentions.as_deref(), Some("3"));
    harness.intent(Intent::OpenHome);
    assert_eq!(busy(&harness).cards[0].mentions.as_deref(), Some("3"));
}

/// F169 : « Rejoindre » ouvre le serveur et rejoint le salon de la carte.
#[test]
fn join_from_a_card_opens_the_server_and_joins() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 1, 1, 0)]);
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::JoinFromHome(ServerId(2), channel(SALON)));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::JoinVoice { server: ServerId(2), channel: joined } if *joined == channel(SALON)
    )));
    assert_eq!(harness.server_view().id, ServerId(2));
    assert_eq!(harness.states.voice, Some((ServerId(2), channel(SALON))));
    // Déjà dans le salon : il s'affiche, sans rejoindre de nouveau.
    harness.intent(Intent::OpenHome);
    let again = harness.intent(Intent::JoinFromHome(ServerId(2), channel(SALON)));
    assert!(
        !again
            .iter()
            .any(|command| matches!(command, Command::JoinVoice { .. }))
    );
    // Un serveur retiré ne fait rien.
    harness.intent(Intent::OpenHome);
    assert!(
        harness
            .intent(Intent::JoinFromHome(ServerId(9), channel(SALON)))
            .is_empty()
    );
    assert!(matches!(harness.view().main, MainView::Home(_)));
}
