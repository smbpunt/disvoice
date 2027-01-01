//! The settings written and read back at each level, and what leaves with a
//! role, a category or a channel (F604, F611, X196).

use disvoice_protocol::{CategoryName, Position, RoleId, SettingKey};

use super::*;
use crate::channel_settings::fixtures::{every_own, full_draft, list, lists, open, starting};
use crate::layout::{CategoryWriter, ChannelWriter};
use crate::rights::fixtures::{EVERYONE, MEMBER};
use crate::server_info::{Layout, LayoutStore, StoredCategory, StoredChannel};

use ChannelAction::{Control, Launch, View};

/// A category that holds a channel, both with no settings of their own.
fn server() -> (SqliteStore, StoredCategory, StoredChannel) {
    let mut store = SqliteStore::open_in_memory().unwrap();
    crate::storage::publication::tests::initialize(&mut store);
    let name = CategoryName::new("cat").unwrap();
    let category = store.insert_category(&name, Position(0)).unwrap();
    let mut draft = full_draft("canal", OwnSettings::default());
    draft.category_id = Some(category);
    draft.own = OwnSettings::default();
    store.insert_channel(&draft).unwrap();
    let Layout {
        mut categories,
        mut channels,
        ..
    } = store.layout().unwrap();
    (store, categories.remove(0), channels.remove(0))
}

/// A new database has the settings of a new server, and what is created
/// follows all of them.
#[test]
fn a_new_server_starts_with_its_settings() {
    let (store, category, channel) = server();
    assert_eq!(store.layout().unwrap().defaults, starting());
    assert_eq!(category.own, OwnSettings::default());
    assert_eq!(channel.own, OwnSettings::default());
}

/// F611: everything at each level, then one setting less at a time.
#[test]
fn each_setting_is_read_back_at_each_level() {
    let (mut store, mut category, mut channel) = server();
    let every = every_own(&[EVERYONE, MEMBER]);
    for key in SettingKey::all().map(Some).chain([None]) {
        let mut own = every.clone();
        if let Some(key) = key {
            own.reset(key);
        }
        (category.own, channel.own) = (own.clone(), every.clone());
        store.save_categories(&[category.clone()]).unwrap();
        store.save_channels(&[channel.clone()]).unwrap();
        let read = store.layout().unwrap();
        assert_eq!(read.categories[0].own, own, "{key:?}");
        assert_eq!(read.channels[0].own, every, "{key:?}");
        (category.own, channel.own) = (every.clone(), own.clone());
        store.save_categories(&[category.clone()]).unwrap();
        store.save_channels(&[channel.clone()]).unwrap();
        let read = store.layout().unwrap();
        assert_eq!(read.categories[0].own, every, "{key:?}");
        assert_eq!(read.channels[0].own, own, "{key:?}");
    }
    let mut defaults = open();
    *defaults.allowed.get_mut(Control) = list(&[MEMBER]);
    (defaults.history, defaults.bitrate) = (HistoryMode::Full, Bitrate::from_kbps(96).unwrap());
    (
        defaults.formatting,
        defaults.keep_files,
        defaults.keep_messages,
    ) = (
        ChannelFormatting::Disabled,
        Retention::Days30,
        Retention::Days90,
    );
    store.save_defaults(&defaults).unwrap();
    assert_eq!(store.layout().unwrap().defaults, defaults);
}

/// F611: an empty list is read back as its own.
#[test]
fn an_empty_list_stays_its_own() {
    let (mut store, _, mut channel) = server();
    channel.own = lists(&[(View, &[])]);
    store.save_channels(&[channel.clone()]).unwrap();
    let read = store.layout().unwrap().channels.remove(0);
    assert_eq!(
        read.own.allowed.get(View),
        &Inherited::Own(RoleList::default())
    );
    assert_eq!(read.own.allowed.get(Launch), &Inherited::Follow);
}

/// X196: a deleted role leaves the lists of every level, and the list that it
/// leaves empty is not one that follows.
#[test]
fn a_deleted_role_leaves_the_lists() {
    let (mut store, mut category, mut channel) = server();
    category.own = lists(&[(View, &[MEMBER]), (Launch, &[EVERYONE, MEMBER])]);
    channel.own = lists(&[(View, &[MEMBER])]);
    store.save_categories(&[category]).unwrap();
    store.save_channels(&[channel]).unwrap();
    let member = RoleId::new(MEMBER).unwrap();
    let sql = "DELETE FROM roles WHERE id = ?1";
    let gone = store.connection.execute(sql, [member.get() as i64]);
    assert_eq!(gone.unwrap(), 1);
    // Written behind the back of the store.
    store.forget_channels();
    let read = store.layout().unwrap();
    let left = lists(&[(View, &[]), (Launch, &[EVERYONE])]);
    assert_eq!(read.categories[0].own, left);
    assert_eq!(read.channels[0].own, lists(&[(View, &[])]));
    assert!(
        read.defaults
            .allowed
            .iter()
            .all(|(_, l)| l.ids().is_empty())
    );
}

/// The lists of a category or of a channel leave with it, and not those of
/// another.
#[test]
fn the_lists_leave_with_their_scope() {
    let (mut store, mut category, mut channel) = server();
    (category.own, channel.own) = (every_own(&[MEMBER]), every_own(&[MEMBER]));
    store.save_categories(&[category.clone()]).unwrap();
    store.save_channels(&[channel.clone()]).unwrap();
    let count = |store: &SqliteStore| -> (i64, i64) {
        let sql = "SELECT (SELECT COUNT(*) FROM permission_lists),
                          (SELECT COUNT(*) FROM permission_list_roles)";
        let row = store
            .connection
            .query_row(sql, [], |row| Ok((row.get(0)?, row.get(1)?)));
        row.unwrap()
    };
    assert_eq!(count(&store), (30, 28));
    store.delete_channel(channel.id).unwrap();
    assert_eq!(count(&store), (20, 18));
    store.delete_category(category.id).unwrap();
    assert_eq!(count(&store), (10, 8));
}

/// A word that no version writes is said, not guessed.
#[test]
fn an_unknown_word_is_corrupt() {
    for unread in [
        history_from_sql("x").err(),
        formatting_from_sql("x").err(),
        retention_from_sql("x").err(),
        action_from_sql("x").err(),
    ] {
        assert!(matches!(unread, Some(StoreError::Corrupt(_))), "{unread:?}");
    }
}
