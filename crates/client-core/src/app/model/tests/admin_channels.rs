//! The "Channels" tab (F580, F582, F583): its list in the order of the left
//! bar, the creations, and the settings of a channel. Helpers shared by the
//! tests of these settings.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    CategoryId, CategoryInfo, CategoryName, ChannelInfo, ChannelName, Retention, ServerMessage,
    SettingValue, SettingsEvent, SettingsScope,
};

use super::admin_page_escape::{page, to_another_tab_and_back};
use super::scope_settings::all_own;
use super::storage::{A, advance, panel};
use super::{ANNONCES, BOB, DISCUSSION, Harness, SALON, channel, user};
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminTab, AdminTarget, Field, Intent,
    SettingsPane,
};
use crate::app::view::{AdminChannelView, AdminView, ChannelKindView, FlatSettings};

pub(super) fn act(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

/// The other settings shown.
pub(super) fn settings(harness: &Harness) -> FlatSettings {
    let shown = panel(harness).channels.settings.expect("settings shown");
    FlatSettings::of(&shown).expect("the other settings, read")
}

/// This channel, as what a setting is set for.
pub(super) fn of_channel(id: u64) -> SettingsScope {
    SettingsScope::Channel {
        channel_id: channel(id),
    }
}

/// Files, or messages, of this channel kept so long.
pub(super) fn files_kept(id: u64, keep_files: Retention) -> AdminChannelIntent {
    AdminChannelIntent::Set(of_channel(id), SettingValue::KeepFiles { keep_files })
}

pub(super) fn messages_kept(id: u64, keep_messages: Retention) -> AdminChannelIntent {
    AdminChannelIntent::Set(of_channel(id), SettingValue::KeepMessages { keep_messages })
}

/// The gear of this channel, then its other settings as the server has them:
/// each its own. The clock stops: they are not read again meanwhile.
pub(super) fn open_settings(harness: &mut Harness, id: u64) -> FlatSettings {
    advance(harness, Duration::ZERO);
    harness.intent(act(AdminChannelIntent::OpenSettings(of_channel(id))));
    harness.intent(act(AdminChannelIntent::ShowPane(SettingsPane::Others)));
    settings_read(harness);
    let shown = settings(harness);
    assert_eq!(shown.scope, of_channel(id));
    shown
}

/// The server answers the settings of the channel shown, if there is one.
fn settings_read(harness: &mut Harness) {
    let Some(shown) = panel(harness).channels.settings else {
        return;
    };
    let SettingsScope::Channel { channel_id } = shown.scope else {
        return;
    };
    let info = harness.states.servers[&A].channel(channel_id).unwrap();
    let settings = Box::new(all_own(info));
    let event = SettingsEvent::Settings {
        scope: shown.scope,
        settings,
    };
    harness.message(A, ServerMessage::Settings(event));
}

/// The channels of the list, whatever their category.
pub(super) fn rows(view: &AdminView) -> Vec<&AdminChannelView> {
    let groups = view.channels.groups.iter();
    groups.flat_map(|group| &group.channels).collect()
}

/// The layout becomes what `change` makes of it.
pub(super) fn layout(
    harness: &mut Harness,
    change: impl FnOnce(&mut Vec<CategoryInfo>, &mut Vec<ChannelInfo>),
) {
    let state = &harness.states.servers[&A];
    let mut categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    change(&mut categories, &mut channels);
    let event = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(A, event);
    settings_read(harness);
}

/// The list as it reads: each category, then its channels.
fn listed(harness: &Harness) -> Vec<(Option<String>, Vec<String>)> {
    let view = panel(harness);
    let groups = view.channels.groups.into_iter();
    groups
        .map(|group| {
            let channels = group.channels.into_iter().map(|row| row.name.text);
            (group.category.map(|row| row.name.text), channels.collect())
        })
        .collect()
}

/// The left bar, the same way.
fn left_bar(harness: &Harness) -> Vec<(Option<String>, Vec<String>)> {
    let groups = harness.server_view().groups.into_iter();
    groups
        .map(|group| {
            let channels = group.channels.into_iter().map(|item| item.name);
            (group.name, channels.collect())
        })
        .collect()
}

/// F580: the same order as the left bar, those outside a category first, an
/// empty category kept; also once the server has moved everything.
#[test]
fn the_list_follows_the_left_bar() {
    let mut harness = page(AdminTab::Channels);
    let shown = listed(&harness);
    assert_eq!(shown[0], (None, vec!["annonces".to_owned()]));
    assert_eq!(shown[2], (Some("Vide".to_owned()), Vec::new()));
    assert_eq!(shown, left_bar(&harness));
    layout(&mut harness, |categories, channels| {
        categories.reverse();
        channels.reverse();
        for info in channels.iter_mut() {
            info.category_id = match info.category_id {
                None => CategoryId::new(2).ok(),
                Some(_) => None,
            };
        }
    });
    let moved = listed(&harness);
    assert_eq!(
        moved[0],
        (None, vec!["salon".to_owned(), "discussion".to_owned()])
    );
    assert_eq!(moved, left_bar(&harness));
    layout(&mut harness, |_, channels| {
        for info in channels {
            info.category_id = CategoryId::new(1).ok();
        }
    });
    assert_eq!(listed(&harness).len(), 2, "nothing outside a category");
    assert_eq!(listed(&harness), left_bar(&harness));
}

/// F580: a row says what its commands do.
#[test]
fn a_row_says_what_it_does() {
    let harness = page(AdminTab::Channels);
    let view = panel(&harness);
    let salon = rows(&view)[2];
    assert_eq!(salon.kind, ChannelKindView::Voice);
    assert_eq!(
        salon.delete.hint,
        "Supprimer le canal et tout son historique"
    );
    let category = view.channels.groups[1].category.as_ref().unwrap();
    assert_eq!(
        category.delete.hint,
        "Supprimer la catégorie ; ses canaux restent"
    );
}

/// F582: the category of the channel to create, back to none once it is gone.
#[test]
fn the_category_of_a_new_channel() {
    let mut harness = page(AdminTab::Channels);
    let parent = |harness: &Harness| panel(harness).channels.new_parent;
    assert_eq!(parent(&harness).value, "Hors catégorie");
    let shown = parent(&harness);
    harness.choose(&shown, "Vide");
    assert_eq!(parent(&harness).value, "Vide");
    layout(&mut harness, |categories, _| {
        categories.retain(|category| category.name.as_str() != "Vide");
    });
    assert_eq!(parent(&harness).value, "Hors catégorie");
}

/// F582: « Nouvelle catégorie » pressed again keeps what is typed, Escape
/// closes its field; another tab keeps a name typed, not an empty field.
#[test]
fn the_field_of_a_new_category() {
    let mut harness = page(AdminTab::Channels);
    let typed = |harness: &Harness| panel(harness).channels.new_category.map(|name| name.text);
    let open = || act(AdminChannelIntent::NewCategory);
    harness.intent(open());
    assert_eq!(typed(&harness).as_deref(), Some(""));
    to_another_tab_and_back(&mut harness);
    assert_eq!(typed(&harness), None);
    harness.intent(open());
    harness.intent(Intent::Edit(Field::NewCategory, "Raids".into()));
    harness.intent(open());
    to_another_tab_and_back(&mut harness);
    assert_eq!(typed(&harness).as_deref(), Some("Raids"));
    harness.intent(Intent::Cancel);
    assert_eq!(typed(&harness), None);
}

/// Its « Annuler » closes it alone; from another tab, Escape does not touch the
/// name kept there (F578).
#[test]
fn a_category_typed_is_given_up_from_its_tab_only() {
    let mut harness = page(AdminTab::Channels);
    let typed = |harness: &Harness| panel(harness).channels.new_category.is_some();
    harness.intent(act(AdminChannelIntent::NewCategory));
    harness.intent(Intent::Edit(Field::NewCategory, "Raids".into()));
    open_settings(&mut harness, SALON);
    harness.intent(act(AdminChannelIntent::CancelCategory));
    assert!(!typed(&harness));
    assert!(panel(&harness).channels.settings.is_some());
    harness.intent(act(AdminChannelIntent::NewCategory));
    harness.intent(Intent::Edit(Field::NewCategory, "Raids".into()));
    let ban = AdminMemberIntent::StartBan(user(BOB));
    for action in [
        AdminIntent::ShowTab(AdminTab::Members),
        AdminIntent::Members(ban),
    ] {
        harness.intent(Intent::Admin(action));
    }
    assert!(panel(&harness).members.ban().is_some());
    harness.intent(Intent::Cancel);
    assert!(
        panel(&harness).members.ban().is_none(),
        "at the first press"
    );
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    assert!(typed(&harness));
}

/// F583: the gear shows the settings, those of a voice channel with what only
/// it has; another gear replaces them, the cross closes them.
#[test]
fn the_gear_shows_the_settings() {
    let mut harness = page(AdminTab::Channels);
    assert!(panel(&harness).channels.settings.is_none());
    let text = open_settings(&mut harness, ANNONCES);
    assert_eq!(
        (text.name.as_str(), text.place.as_str()),
        ("annonces", "Canal texte · Hors catégorie")
    );
    assert!(text.bitrate.is_none());
    let voice = open_settings(&mut harness, SALON);
    assert_eq!(voice.place, "Canal vocal · Jeux");
    assert!(voice.bitrate.is_some());
    let view = panel(&harness);
    let open: Vec<_> = rows(&view)
        .into_iter()
        .filter(|row| row.gear.as_ref().is_some_and(|gear| gear.open))
        .collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, channel(SALON));
    harness.intent(act(AdminChannelIntent::CloseSettings));
    assert!(panel(&harness).channels.settings.is_none());
}

/// F583: the channel deleted during its settings, here or by someone else:
/// they empty, and Escape then closes the page at once.
#[test]
fn a_deleted_channel_empties_its_settings() {
    let mut harness = page(AdminTab::Channels);
    open_settings(&mut harness, DISCUSSION);
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.id != channel(SALON));
    });
    assert_eq!(
        settings(&harness).scope,
        of_channel(DISCUSSION),
        "another one"
    );
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.id != channel(DISCUSSION));
    });
    assert!(panel(&harness).channels.settings.is_none());
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F583: a channel renamed or moved by another admin follows in its settings.
#[test]
fn the_settings_follow_the_server() {
    let mut harness = page(AdminTab::Channels);
    open_settings(&mut harness, DISCUSSION);
    layout(&mut harness, |categories, channels| {
        categories[1].name = CategoryName::new("Raids").unwrap();
        let found = channels
            .iter_mut()
            .find(|info| info.id == channel(DISCUSSION));
        let info = found.unwrap();
        info.name = ChannelName::new("blabla").unwrap();
        info.category_id = Some(categories[1].id);
    });
    let shown = settings(&harness);
    assert_eq!(shown.name, "blabla");
    assert_eq!(shown.place, "Canal texte · Raids");
}

/// A member sends nothing from the tab, and an unknown channel opens nothing.
#[test]
fn nothing_opens_without_its_channel() {
    let mut harness = page(AdminTab::Channels);
    harness.intent(act(AdminChannelIntent::OpenSettings(of_channel(999))));
    assert!(panel(&harness).channels.settings.is_none());
    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    let delete = AdminChannelIntent::Delete(AdminTarget::Channel(channel(SALON)));
    assert!(member.intent(act(delete)).is_empty());
}
