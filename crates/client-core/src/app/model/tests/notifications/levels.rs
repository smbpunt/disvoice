//! Levels (F342, F343, F354, I1): set through the menu, kept locally,
//! inherited, taken out of every count, dropped with their place.

use disvoice_protocol::{MentionSet, ServerMessage};

use super::super::home::{home, set_unread, unread};
use super::super::library::library;
use super::super::{ANNONCES, DISCUSSION, channel};
use super::{ADDRESS, SERVER, behind, cues, naming_me, said, saved, set_level, shown};
use crate::app::command::Command;
use crate::app::intent::{Intent, LevelTarget, NotifyIntent};
use crate::app::view::HomePage;
use crate::audio::CueKind;
use crate::desktop::Badge;
use crate::notify::{Level, PlaceKind};

/// F342, F360: an ordinary message warns only in a channel set to
/// "All", with the "Message" sound; the level is kept locally, never sent.
#[test]
fn a_channel_set_to_all_warns_of_every_message() {
    let mut harness = behind();
    let quiet = harness.message(SERVER, said(40, DISCUSSION, "bonjour", MentionSet::none()));
    assert!(shown(&quiet).is_empty() && cues(&quiet).is_empty());
    let commands = set_level(
        &mut harness,
        LevelTarget::Place(channel(DISCUSSION)),
        Level::All,
    );
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::Request { .. })),
        "no level is sent to the server"
    );
    let prefs = saved(&commands).expect("saved");
    assert_eq!(
        prefs
            .levels(ADDRESS)
            .place(channel(DISCUSSION), crate::notify::PlaceKind::Channel),
        Level::All
    );
    let loud = harness.message(SERVER, said(41, DISCUSSION, "bonjour", MentionSet::none()));
    assert_eq!(shown(&loud).len(), 1);
    assert_eq!(cues(&loud), [CueKind::Message]);
}

/// F343, F354: a server set to "Nothing": no notification, no sound, no
/// pill, nothing on its rail item, the app badge or the home; the bell of
/// each place is crossed; its channels still read.
#[test]
fn a_server_set_to_nothing_counts_nowhere() {
    let mut harness = behind();
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 3, 1, 0)]);
    set_level(&mut harness, LevelTarget::Server, Level::Nothing);
    let commands = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert!(shown(&commands).is_empty() && cues(&commands).is_empty());
    let view = harness.server_view();
    let discussion = view
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.id == channel(DISCUSSION))
        .expect("discussion");
    assert!(discussion.muted);
    assert_eq!(
        (discussion.unread.clone(), discussion.mentions.clone()),
        (None, None)
    );
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Nothing);
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert!(
        state.unread(channel(DISCUSSION)) > 0,
        "the server still counts"
    );
    let item = &harness.view().servers[0];
    assert_eq!((item.unread.clone(), item.mentions.clone()), (None, None));
    harness.intent(Intent::OpenHome);
    assert!(matches!(home(&harness).page, HomePage::Calm(_)));
    harness.intent(Intent::OpenServers);
    let card = &library(&harness).unfiled[0];
    assert!(!card.mentioned, "nothing on its card");
}

/// F342: the channel set apart keeps its own level under a server set
/// to "Nothing"; the menu shows the level that applies.
#[test]
fn a_place_keeps_its_own_level_under_its_server() {
    let mut harness = behind();
    set_level(&mut harness, LevelTarget::Server, Level::Nothing);
    set_level(
        &mut harness,
        LevelTarget::Place(channel(DISCUSSION)),
        Level::Mentions,
    );
    let commands = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert_eq!(shown(&commands).len(), 1);
    harness.intent(Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(
        channel(ANNONCES),
    ))));
    let menu = harness.server_view().level_menu.expect("menu");
    let selected: Vec<bool> = menu.options.iter().map(|option| option.selected).collect();
    assert_eq!(selected, [false, false, true], "inherited from the server");
}

/// F65: the server menu offers "Notifications", which opens the level
/// menu of the server; any other action closes it.
#[test]
fn the_server_menu_opens_the_level_menu() {
    let mut harness = behind();
    harness.intent(Intent::ToggleServerMenu);
    let item = harness
        .server_view()
        .menu
        .expect("server menu")
        .into_iter()
        .find(|item| *item == crate::app::view::ServerMenuItem::Notifications)
        .expect("Notifications entry");
    harness.intent(item.intent(SERVER));
    let menu = harness.server_view().level_menu.expect("level menu");
    assert_eq!(menu.target, LevelTarget::Server);
    assert_eq!(menu.title, "Notifications");
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::SelectServer(SERVER));
    assert!(harness.server_view().level_menu.is_none());
}

/// F342: the levels of a removed server are forgotten and saved so.
#[test]
fn removing_a_server_forgets_its_levels() {
    let mut harness = behind();
    set_level(&mut harness, LevelTarget::Server, Level::All);
    harness.intent(Intent::RemoveServer(SERVER));
    let commands = harness.intent(Intent::ConfirmRemoveServer);
    let prefs = saved(&commands).expect("saved");
    assert!(prefs.servers.is_empty());
}

/// F343: one channel set to "Nothing" is silent and crossed alone; the
/// channel beside it still warns.
#[test]
fn one_channel_set_to_nothing_is_silent_alone() {
    let mut harness = behind();
    set_level(
        &mut harness,
        LevelTarget::Place(channel(DISCUSSION)),
        Level::Nothing,
    );
    let silent = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert!(shown(&silent).is_empty() && cues(&silent).is_empty());
    let view = harness.server_view();
    let muted: Vec<bool> = view
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .filter(|item| [channel(DISCUSSION), channel(ANNONCES)].contains(&item.id))
        .map(|item| (item.id == channel(DISCUSSION)) == item.muted)
        .collect();
    assert_eq!(muted, [true, true], "only discussion is crossed");
    let heard = harness.message(SERVER, said(41, ANNONCES, "@alice", naming_me()));
    assert_eq!(shown(&heard).len(), 1);
    assert_eq!(cues(&heard), [CueKind::Mention]);
}

/// F343, F354: the unreads of a channel set to "Nothing" leave the
/// count of the server's card; the others stay.
#[test]
fn the_card_counts_without_the_places_set_to_nothing() {
    let mut harness = behind();
    set_unread(
        &mut harness,
        1,
        "Un",
        vec![unread(DISCUSSION, 3, 0, 0), unread(ANNONCES, 2, 0, 0)],
    );
    set_level(
        &mut harness,
        LevelTarget::Place(channel(DISCUSSION)),
        Level::Nothing,
    );
    harness.intent(Intent::OpenServers);
    assert_eq!(library(&harness).unfiled[0].meta, "2 non lus");
}

/// I1: a channel gone from the layout loses its level, saved so: the
/// server may give its identifier to the next place.
#[test]
fn a_deleted_channel_loses_its_level() {
    let mut harness = behind();
    set_level(
        &mut harness,
        LevelTarget::Place(channel(DISCUSSION)),
        Level::Nothing,
    );
    let state = harness.states.servers.get(&SERVER).expect("server");
    let categories = state.categories().to_vec();
    let channels: Vec<_> = state
        .channels()
        .iter()
        .filter(|info| info.id != channel(DISCUSSION))
        .cloned()
        .collect();
    let commands = harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    let prefs = saved(&commands).expect("saved");
    assert_eq!(
        prefs
            .levels(ADDRESS)
            .own(channel(DISCUSSION), PlaceKind::Channel),
        None
    );
}

/// M8: a level is set only through an open menu, on its server.
#[test]
fn a_level_needs_its_menu() {
    let mut harness = behind();
    let commands = harness.intent(Intent::Notify(NotifyIntent::SetLevel(
        LevelTarget::Server,
        Level::All,
    )));
    assert!(saved(&commands).is_none());
    assert_eq!(harness.model.levels(SERVER).server(), Level::Mentions);
}
