//! Home (F150 to F153, F167 to F169): launch on the home,
//! "← Home", figures of connected servers only, cards and click
//! on a card, "Join".

use crate::state::Role;
use disvoice_protocol::{History, HistoryState, PinnedMessages, ServerMessage, UnreadCount};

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

/// Unreads of a channel: total, personal mentions, `@all` mentions.
pub(super) fn unread(channel_id: u64, count: u64, personal: u64, everyone: u64) -> UnreadCount {
    UnreadCount {
        channel_id: channel(channel_id),
        count,
        mentions: personal,
        everyone_mentions: everyone,
        replies: 0,
    }
}

/// Replaces the unreads of a connected server, like a resynchronization.
pub(super) fn set_unread(harness: &mut Harness, id: u32, name: &str, counts: Vec<UnreadCount>) {
    let mut welcome = welcome(name, Role::Member);
    welcome.server.unread = counts;
    resync(harness, id, &welcome);
}

/// Same unreads, nobody in voice on this server.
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
        other => panic!("home expected, got {other:?}"),
    }
}

/// Accueil ordinaire.
pub(super) fn busy(harness: &Harness) -> BusyHomeView {
    match home(harness).page {
        HomePage::Busy(busy) => busy,
        HomePage::Calm(calm) => panic!("ordinary home expected, got {calm:?}"),
    }
}

/// Values of the six figures, in displayed order.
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

/// Open channel: the one whose first history page is requested.
fn opened(commands: &[Command]) -> Option<u64> {
    history_request(commands).map(|(channel, _)| channel.get())
}

/// F150: at launch, the home is displayed, no server is
/// selected, and nothing is marked as read.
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
    // The 12 unreads of "discussion" remain to be read; Bob is in voice.
    assert_eq!(figures(&busy(&harness)), [12, 0, 0, 0, 1, 1]);
}

/// F150, F165: the house leaves the displayed server for the home.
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

/// F150, F172: without a server, the home is the invitation to add one.
#[test]
fn home_without_server_invites_to_add_one() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().main, MainView::Empty);
    harness.intent(Intent::OpenHome);
    assert_eq!(harness.view().main, MainView::Empty);
}

/// F151, F168: a server reconnecting or connecting counts in
/// no figure, only in "unreachable".
#[test]
fn unreachable_servers_are_left_out_of_the_figures() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 20, 1, 0)]);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 30, 2, 1)]);
    harness.intent(Intent::OpenHome);
    assert_eq!(home(&harness).unreachable, None);
    assert_eq!(figures(&busy(&harness)), [50, 3, 0, 1, 2, 2]);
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
    assert_eq!(figures(&page), [20, 1, 0, 0, 1, 1]);
    assert_eq!(card_names(&page), ["Un"]);
}

/// F168: mentions of your name are in coral when there are any, and
/// only then.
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

/// F153, F169: cards sorted by personal mentions, then `@all`,
/// then unreads, then list order; content of a card.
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
    assert_eq!(figures(&page), [14, 1, 0, 2, 4, 3]);
    assert_eq!(card_names(&page), ["Quatre", "Deux", "Trois", "Un"]);
    assert_eq!(
        page.cards[1],
        HomeCardView {
            server: ServerId(2),
            monogram: Monogram::of("Deux"),
            photo: None,
            name: "Deux".to_owned(),
            online: "2 en ligne · 12 membres".to_owned(),
            unread: "2 non lus".to_owned(),
            mentions: Some("1".to_owned()),
            voice: None,
        }
    );
    // Bob is in the room of the other servers.
    assert_eq!(
        page.cards[0].voice,
        Some(CardVoiceView {
            channel: channel(SALON),
            text: "salon · 1 en vocal".to_owned(),
        })
    );
    assert_eq!(page.cards[0].unread, "1 non lu");
}

/// F153: the card opens the server on its most active channel; once
/// read, the home follows.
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
    let page = ServerMessage::History(History {
        channel_id: channel(SALON),
        messages: vec![message(40, SALON, BOB)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    });
    assert!(marked_read(&harness.message(ServerId(2), page)));
    harness.intent(Intent::OpenHome);
    let deux = busy(&harness)
        .cards
        .into_iter()
        .find(|card| card.name == "Deux")
        .map(|card| (card.unread, card.mentions));
    assert_eq!(deux, Some(("15 non lus".to_owned(), None)));
}

/// F153: on a tie, the first channel in list order (outside a
/// category first) is opened.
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
    // Only "discussion" has an `@all` mention in addition: it goes first.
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

/// F152: the mention pills of the channel and the server keep their
/// total; the card shows personal mentions and `@all` together.
#[test]
fn mention_pills_keep_the_total() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 4, 1, 2)]);
    assert_eq!(harness.view().servers[0].mentions.as_deref(), Some("3"));
    harness.intent(Intent::OpenHome);
    assert_eq!(busy(&harness).cards[0].mentions.as_deref(), Some("3"));
}

/// F169: "Join" opens the server and joins the card's room.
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
    // Already in the room: it is displayed, without joining again.
    harness.intent(Intent::OpenHome);
    let again = harness.intent(Intent::JoinFromHome(ServerId(2), channel(SALON)));
    assert!(
        !again
            .iter()
            .any(|command| matches!(command, Command::JoinVoice { .. }))
    );
    // A removed server does nothing.
    harness.intent(Intent::OpenHome);
    assert!(
        harness
            .intent(Intent::JoinFromHome(ServerId(9), channel(SALON)))
            .is_empty()
    );
    assert!(matches!(harness.view().main, MainView::Home(_)));
}
