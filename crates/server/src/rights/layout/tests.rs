//! What each one is told of the channels, and of what they may do there (F597,
//! F604, X211), from the configuration file of a new server too.

use disvoice_protocol::{
    AdminToken, CategoryId, CategoryName, HistoryMode, Position, Retention, ServerName, Timestamp,
};

use super::*;
use crate::bootstrap::InitialSettings;
use crate::channel_settings::OwnSettings as Own;
use crate::channel_settings::fixtures::{channel, every_own, lists, open_layout, reserved};
use crate::provisioning::{Stamp, seed_and_apply};
use crate::rights::HistoryFloor;
use crate::rights::channel_fixtures::channels_of;
use crate::rights::fixtures::{EVERYONE, MEMBER, Rank, powers};
use crate::server_info::LayoutStore;
use crate::storage::SqliteStore;

use ChannelAction::{
    Control, Launch, MentionEveryone, React, SendFiles, Share, Speak, View, Webcam, Write,
};

fn viewer(rank: Rank) -> Viewer {
    Viewer::new(powers(rank), HistoryFloor::default())
}

fn chan(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn category(id: u64, own: Own) -> StoredCategory {
    StoredCategory {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(format!("cat{id}")).unwrap(),
        position: Position(0),
        own,
    }
}

fn inside(id: u64, category: u64, own: Own) -> StoredChannel {
    StoredChannel {
        category_id: Some(CategoryId::new(category).unwrap()),
        ..channel(id, ChannelType::Text, own)
    }
}

/// What this rank is told of them.
fn told(rank: Rank, channels: &Channels) -> VisibleLayout {
    visible_layout(viewer(rank), channels)
}

fn actions(of: &ChannelInfo) -> Vec<ChannelAction> {
    of.can.iter().collect()
}

/// A server just created from the file that is provided with the program.
fn new_server() -> (SqliteStore, std::sync::Arc<Channels>) {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let text = crate::config::DEFAULT_CONFIG;
    let settings = InitialSettings {
        name: ServerName::new("Neuf").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([2; 16]),
        now: Timestamp(0),
    };
    let stamp = Stamp {
        now: Timestamp(0),
        author: None,
    };
    let file = crate::config::parse(text).unwrap();
    seed_and_apply(&mut store, &settings, (&file, text), stamp).unwrap();
    let channels = store.channels_now().unwrap();
    (store, channels)
}

/// F597, X210: whoever arrives on a new server, action by action: they only see
/// "accueil", where they read and write, and nothing else; then what the role
/// of the members brings.
#[test]
fn a_newcomer_only_has_the_welcome_channel() {
    let (_store, channels) = new_server();
    let seen = |rank| {
        let told = told(rank, &channels);
        let channels = told.channels.iter();
        let seen = channels.map(|channel| (channel.name.as_str().to_owned(), actions(channel)));
        (told.categories.len(), seen.collect::<Vec<_>>())
    };
    let (categories, newcomer) = seen(Rank::Visitor);
    assert_eq!(newcomer, [("accueil".to_owned(), vec![View, Write])]);
    assert_eq!(categories, 0, "nor the name of a category");

    let (_, member) = seen(Rank::Member);
    let chat = vec![View, Write, React, SendFiles];
    let mut voice = chat.clone();
    voice.extend([Speak, Share, Webcam, Launch]);
    assert_eq!(member.len(), channels.layout().channels.len());
    for (shown, stored) in member.iter().zip(&channels.layout().channels) {
        let expected = match stored.channel_type {
            ChannelType::Text => &chat,
            ChannelType::Voice => &voice,
        };
        assert_eq!(&shown.1, expected, "{}", shown.0);
    }
    for (name, can) in seen(Rank::Admin).1 {
        assert!(can.contains(&MentionEveryone), "{name}");
    }
}

/// F604: what does not exist in a text channel is never said to be allowed.
#[test]
fn a_text_channel_has_no_action_of_the_voice() {
    let text = vec![channel(1, ChannelType::Text, every_own(&[EVERYONE]))];
    let channels = channels_of(open_layout(text));
    for rank in [Rank::Visitor, Rank::Admin] {
        let told = told(rank, &channels);
        let chat = [View, Write, React, SendFiles, MentionEveryone];
        assert_eq!(actions(&told.channels[0]), chat);
    }
}

/// X198: invited to a voice that they do not see, they speak there whatever the
/// list, and share, show themselves, launch and control as their roles say;
/// nothing of its chat, not even to see it.
#[test]
fn a_guest_has_the_voice_and_what_their_roles_say() {
    let own = lists(&[
        (View, &[]),
        (Write, &[EVERYONE]),
        (Speak, &[]),
        (Share, &[EVERYONE]),
        (Webcam, &[]),
        (Launch, &[MEMBER]),
        (Control, &[EVERYONE]),
    ]);
    let channels = channels_of(open_layout(vec![channel(1, ChannelType::Voice, own)]));
    let invited = |rank, guest| {
        let viewer = Viewer {
            guest: Some(chan(guest)),
            ..viewer(rank)
        };
        let told = visible_layout(viewer, &channels);
        told.channels.iter().map(actions).collect::<Vec<_>>()
    };
    assert_eq!(invited(Rank::Visitor, 1), [vec![Speak, Share, Control]]);
    assert_eq!(
        invited(Rank::Member, 1),
        [vec![Speak, Share, Launch, Control]]
    );
    assert!(invited(Rank::Visitor, 2).is_empty(), "invited elsewhere");
}

/// X211: a category is told to whoever sees one of its channels; empty, to
/// whoever would see what is put in it.
#[test]
fn a_category_is_told_with_what_it_holds() {
    let view = |roles: &[u64]| lists(&[(View, roles)]);
    let layout = Layout {
        categories: vec![
            category(1, Own::default()),
            category(2, Own::default()),
            category(3, reserved()),
            category(4, view(&[MEMBER])),
            category(5, reserved()),
        ],
        ..open_layout(vec![
            // All that the first holds is hidden, the third shows one.
            inside(1, 1, reserved()),
            inside(2, 3, view(&[EVERYONE])),
            inside(3, 3, Own::default()),
        ])
    };
    let channels = channels_of(layout);
    let seen = |rank| {
        let told = told(rank, &channels);
        let categories: Vec<u64> = told.categories.iter().map(|c| c.id.get()).collect();
        let channels: Vec<u64> = told.channels.iter().map(|c| c.id.get()).collect();
        (categories, channels)
    };
    assert_eq!(seen(Rank::Visitor), (vec![2, 3], vec![2]));
    assert_eq!(seen(Rank::Member), (vec![2, 3, 4], vec![2]));
    assert_eq!(seen(Rank::Admin), (vec![1, 2, 3, 4, 5], vec![1, 2, 3]));
}

/// F611: each one receives the values that apply; only the admins are told
/// how many are its own, and nobody is told a list.
#[test]
fn the_settings_that_apply_are_told_without_the_lists() {
    let own = every_own(&[EVERYONE]);
    let layout = Layout {
        categories: vec![category(1, own)],
        ..open_layout(vec![inside(1, 1, lists(&[(Write, &[MEMBER])]))])
    };
    let channels = channels_of(layout);
    let member = told(Rank::Member, &channels);
    let shown = &member.channels[0];
    assert_eq!(shown.history, HistoryMode::Full);
    assert_eq!(shown.keep_files, Retention::Days7);
    assert_eq!(shown.keep_messages, Retention::Days365);
    assert_eq!(
        (shown.own_settings, member.categories[0].own_settings),
        (None, None)
    );
    let admin = told(Rank::Admin, &channels);
    let counts = (
        admin.channels[0].own_settings.map(|own| own.get()),
        admin.categories[0].own_settings.map(|own| own.get()),
    );
    assert_eq!(counts, (Some(1), Some(15)));
    for rank in [Rank::Visitor, Rank::Member, Rank::Admin] {
        let told = told(rank, &channels);
        let text = serde_json::to_string(&(told.categories, told.channels)).unwrap();
        assert!(!text.contains("role") && !text.contains("list"), "{text}");
    }
}
