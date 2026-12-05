//! Accueil (F150 à F153) : lancement sur l'accueil, icône « Accueil »,
//! récap des serveurs connectés seuls, cartes et clic sur une carte.

use disvoice_protocol::{HistoryState, Role, ServerMessage, UnreadCount};

use super::{
    ANNONCES, BOB, DISCUSSION, Harness, SALON, channel, history_request, message, saved, welcome,
};
use crate::app::command::{Command, Origin};
use crate::app::intent::Intent;
use crate::app::view::{HomeCardView, HomeView, MainView, ReadingView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Non-lus d'un canal : total, mentions personnelles, mentions `@tous`.
fn unread(channel_id: u64, count: u64, personal: u64, everyone: u64) -> UnreadCount {
    UnreadCount {
        channel_id: channel(channel_id),
        count,
        mentions: personal,
        everyone_mentions: everyone,
    }
}

/// Remplace les non-lus d'un serveur connecté, comme une resynchronisation.
fn set_unread(harness: &mut Harness, id: u32, name: &str, counts: Vec<UnreadCount>) {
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

fn home(harness: &Harness) -> HomeView {
    match harness.view().main {
        MainView::Home(home) => home,
        other => panic!("accueil attendu, reçu {other:?}"),
    }
}

fn card_names(home: &HomeView) -> Vec<&str> {
    home.cards.iter().map(|card| card.name.as_str()).collect()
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
    harness.states.servers.insert(
        ServerId(1),
        ServerState::from_welcome(&welcome("Un", Role::Member)),
    );
    let commands = harness.event(ServerId(1), ServerEventKind::Synchronized);
    assert!(!marked_read(&commands), "{commands:?}");
    assert_eq!(history_request(&commands), None);
    assert!(harness.view().servers.iter().all(|item| !item.selected));
    // Les 2 non-lus de « discussion » restent à lire.
    assert_eq!(
        home(&harness).reading,
        ReadingView::Figures {
            active_servers: 1,
            unread: 2,
            everyone_mentions: 0,
            personal_mentions: 0,
        }
    );
}

/// F150 : l'icône « Accueil » quitte le serveur affiché pour l'accueil.
#[test]
fn the_home_icon_opens_home() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert!(matches!(harness.view().main, MainView::Server(_)));
    assert!(harness.intent(Intent::OpenHome).is_empty());
    assert!(matches!(harness.view().main, MainView::Home(_)));
    assert!(harness.view().servers.iter().all(|item| !item.selected));
    // Le serveur s'affiche de nouveau par la barre.
    harness.intent(Intent::SelectServer(ServerId(1)));
    assert_eq!(harness.server_view().name, "Un");
}

/// F150 : sans serveur, l'accueil est l'invitation à en ajouter un.
#[test]
fn home_without_server_invites_to_add_one() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().main, MainView::Empty);
    harness.intent(Intent::OpenHome);
    assert_eq!(harness.view().main, MainView::Empty);
}

/// F151 : un serveur en reconnexion ou en connexion ne compte pas dans les
/// chiffres, seulement dans « injoignable(s) ».
#[test]
fn unreachable_servers_are_left_out_of_the_figures() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::OpenHome);
    assert_eq!(home(&harness).unreachable, None);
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
        view.reading,
        ReadingView::Figures {
            active_servers: 1,
            unread: 2,
            everyone_mentions: 0,
            personal_mentions: 0,
        }
    );
    assert_eq!(
        view.unreachable.as_deref(),
        Some("1 serveur(s) injoignable(s)")
    );
    assert_eq!(card_names(&view), ["Un"]);
    harness.event(
        ServerId(1),
        ServerEventKind::Status(ConnectionStatus::Connecting),
    );
    let view = home(&harness);
    assert_eq!(view.reading, ReadingView::AllRead);
    assert_eq!(
        view.unreachable.as_deref(),
        Some("2 serveur(s) injoignable(s)")
    );
    assert!(view.cards.is_empty());
}

/// F151 : tout lu, « Tout est lu » et aucune carte.
#[test]
fn all_read_shows_no_card() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(&mut harness, 1, "Un", Vec::new());
    harness.intent(Intent::OpenHome);
    let view = home(&harness);
    assert_eq!(view.reading, ReadingView::AllRead);
    assert!(view.cards.is_empty());
    assert_eq!(view.unreachable, None);
}

/// F151, F153 : chiffres additionnés, cartes triées par mentions
/// personnelles, puis `@tous`, puis non-lus, puis ordre de la barre.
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
    let view = home(&harness);
    assert_eq!(
        view.reading,
        ReadingView::Figures {
            active_servers: 4,
            unread: 14,
            everyone_mentions: 2,
            personal_mentions: 1,
        }
    );
    assert_eq!(card_names(&view), ["Quatre", "Deux", "Trois", "Un"]);
    assert_eq!(
        view.cards[1],
        HomeCardView {
            server: ServerId(2),
            name: "Deux".to_owned(),
            unread: 2,
            personal_mentions: 0,
            everyone_mentions: 1,
            in_voice: None,
        }
    );
    // Bob est dans le salon des autres serveurs.
    assert_eq!(view.cards[0].in_voice.as_deref(), Some("1 en vocal"));
}

/// F153 : la carte ouvre le serveur sur son canal le plus actif ; une
/// fois lu, l'accueil le suit.
#[test]
fn a_card_opens_the_most_active_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    // « annonces » a le plus de non-lus, « salon » une mention `@tous` :
    // `@tous` passe avant.
    set_unread(
        &mut harness,
        2,
        "Deux",
        vec![unread(ANNONCES, 5, 0, 0), unread(SALON, 1, 0, 1)],
    );
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::OpenHomeCard(ServerId(2)));
    let server = harness.server_view();
    assert_eq!(server.id, ServerId(2));
    assert_eq!(opened(&commands), Some(SALON));
    let shown = server
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.selected)
        .map(|item| item.id.get());
    assert_eq!(shown, Some(SALON));
    // L'historique arrive : le canal affiché est lu.
    let page = ServerMessage::History {
        channel_id: channel(SALON),
        messages: vec![message(40, SALON, BOB)],
        state: HistoryState::Complete,
    };
    assert!(marked_read(&harness.message(ServerId(2), page)));
    harness.intent(Intent::OpenHome);
    let view = home(&harness);
    let deux = view.cards.iter().find(|card| card.name == "Deux");
    assert_eq!(
        deux.map(|card| (card.unread, card.everyone_mentions)),
        Some((5, 0))
    );
}

/// F153 : à égalité, le premier canal dans l'ordre de la liste (hors
/// catégorie d'abord) est ouvert.
#[test]
fn a_card_breaks_channel_ties_by_list_order() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    // « discussion » est avant « annonces » dans les non-lus reçus, mais
    // « annonces » est hors catégorie, donc premier dans la liste affichée.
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
/// total, `@tous` et mentions personnelles ensemble ; l'accueil les montre
/// à part.
#[test]
fn mention_pills_keep_the_total() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 4, 1, 2)]);
    // « annonces » est affiché : « discussion » reste non lu.
    let server = harness.server_view();
    let discussion = server
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.id.get() == DISCUSSION)
        .map(|item| item.mentions.clone());
    assert_eq!(discussion, Some(Some("3".to_owned())));
    assert_eq!(harness.view().servers[0].mentions.as_deref(), Some("3"));
    harness.intent(Intent::OpenHome);
    let card = &home(&harness).cards[0];
    assert_eq!((card.personal_mentions, card.everyone_mentions), (1, 2));
}

/// F153 : tout lu depuis l'affichage de la carte, le serveur s'ouvre comme
/// depuis la barre, sur son canal texte habituel.
#[test]
fn a_card_with_nothing_left_opens_like_the_bar() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 2, "Deux", Vec::new());
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::OpenHomeCard(ServerId(2)));
    let server = harness.server_view();
    assert_eq!(server.id, ServerId(2));
    let shown = server
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.selected)
        .map(|item| item.id.get());
    assert_eq!(shown, Some(ANNONCES));
}
