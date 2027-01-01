//! Settings of the server, of a category and of a channel (F604, F611 to
//! F613): what the panel shows of what the server says, and what each gesture
//! sends. Each setting at each
//! level: `levels`; when they are read again: `reading`; the lists of roles:
//! `who`.

mod levels;
mod reading;
mod who;

use std::time::Duration;

use disvoice_protocol::{
    ActionSetting, ActionSettings, Bitrate, CategoryId, ChannelAction, ChannelFormatting,
    ChannelInfo, ChannelKind, ChannelType, ClientMessage, Followed, HistoryMode, OwnSettings,
    Retention, RoleId, RoleIds, ScopeSettings, ServerMessage, Setting, SettingExceptions,
    SettingKey, SettingState, SettingValue, SettingsEvent, SettingsRequest, SettingsScope,
};

use super::admin_channels::{act, layout, of_channel, rows};
use super::admin_page_escape::page;
use super::admin_roles::{MEMBER, chain, told};
use super::storage::{A, advance, panel};
use super::{ANNONCES, DISCUSSION, Harness, SALON, channel};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminChannelIntent, AdminIntent, AdminTab, Intent, SettingsPane};
use crate::app::view::{
    AllowedView, CheckRowView, CheckState, FollowedSelectView, OriginView, PaneView,
    ScopeContentView, ScopeSettingsView,
};
use crate::i18n::LanguageChoice;

const JEUX: u64 = 1;

fn of_category(id: u64) -> SettingsScope {
    SettingsScope::Category {
        category_id: CategoryId::new(id).unwrap(),
    }
}

fn ids(roles: &[u64]) -> RoleIds {
    let ids = roles.iter().map(|id| RoleId::new(*id).unwrap());
    RoleIds::new(ids.collect()).unwrap()
}

fn follows<T>(value: T, from: SettingsScope) -> Setting<T> {
    Setting {
        state: SettingState::Followed(Followed { value, from }),
        exceptions: SettingExceptions::None,
    }
}

fn own<T>(value: T, above: Option<T>) -> Setting<T> {
    let from = SettingsScope::Server;
    Setting {
        state: SettingState::Own {
            value,
            above: above.map(|value| Followed { value, from }),
        },
        exceptions: SettingExceptions::None,
    }
}

fn kbps(kbps: u32) -> Bitrate {
    Bitrate::from_kbps(kbps).unwrap()
}

/// Each list made by `one`, for what exists in such a channel.
fn lists(kind: ChannelType, one: impl Fn() -> Setting<RoleIds>) -> ActionSettings {
    let actions = ChannelAction::ALL.into_iter();
    let lists = actions
        .filter(|action| action.exists_in(kind))
        .map(|action| ActionSetting {
            action,
            roles: one(),
        });
    ActionSettings::new(lists.collect()).unwrap()
}

/// What the state says of a channel, each value its own.
pub(super) fn all_own(info: &ChannelInfo) -> ScopeSettings {
    let (kind, bitrate) = match info.kind {
        ChannelKind::Text => (ChannelType::Text, None),
        ChannelKind::Voice { bitrate } => (ChannelType::Voice, Some(bitrate)),
    };
    ScopeSettings {
        allowed: lists(kind, || own(ids(&[]), Some(ids(&[MEMBER])))),
        history: own(info.history, Some(HistoryMode::SinceJoin)),
        formatting: own(info.formatting, Some(ChannelFormatting::Enabled)),
        keep_files: own(info.keep_files, Some(Retention::Forever)),
        keep_messages: own(info.keep_messages, Some(Retention::Forever)),
        bitrate: bitrate.map(|bitrate| own(bitrate, Some(kbps(64)))),
    }
}

/// Every setting of a voice channel or of a category, made by these.
fn all(
    roles: impl Fn(RoleIds) -> Setting<RoleIds>,
    history: impl Fn(HistoryMode) -> Setting<HistoryMode>,
    formatting: impl Fn(ChannelFormatting) -> Setting<ChannelFormatting>,
    kept: impl Fn(Retention) -> Setting<Retention>,
    bitrate: impl Fn(Bitrate) -> Setting<Bitrate>,
) -> ScopeSettings {
    ScopeSettings {
        allowed: lists(ChannelType::Voice, || roles(ids(&[MEMBER]))),
        history: history(HistoryMode::SinceJoin),
        formatting: formatting(ChannelFormatting::Enabled),
        keep_files: kept(Retention::Forever),
        keep_messages: kept(Retention::Days30),
        bitrate: Some(bitrate(kbps(64))),
    }
}

/// A place that follows `from` for everything.
fn all_from(from: SettingsScope) -> ScopeSettings {
    all(
        |value| follows(value, from),
        |value| follows(value, from),
        |value| follows(value, from),
        |value| follows(value, from),
        |value| follows(value, from),
    )
}

/// The server, above which there is nothing; or a place where all is its own.
fn all_set(above: bool) -> ScopeSettings {
    fn set<T: Clone>(above: bool) -> impl Fn(T) -> Setting<T> {
        move |value| own(value.clone(), above.then_some(value))
    }
    all(set(above), set(above), set(above), set(above), set(above))
}

/// The list of this action in the settings.
fn list(settings: &mut ScopeSettings, action: ChannelAction, roles: Setting<RoleIds>) {
    let mut lists = settings.allowed.as_slice().to_vec();
    let found = lists.iter_mut().find(|list| list.action == action);
    found.unwrap().roles = roles;
    settings.allowed = ActionSettings::new(lists).unwrap();
}

/// The server tells the settings of a place.
fn answer(harness: &mut Harness, scope: SettingsScope, settings: &ScopeSettings) -> Vec<Command> {
    let settings = Box::new(settings.clone());
    harness.message(
        A,
        ServerMessage::Settings(SettingsEvent::Settings { scope, settings }),
    )
}

/// The "Channels" tab with « Aide », « Modérateur » and « Membre », the clock
/// stopped.
fn tab() -> Harness {
    let mut harness = page(AdminTab::Channels);
    harness.message(A, told(&chain()));
    advance(&mut harness, Duration::ZERO);
    harness
}

/// The gear of this place, not answered yet.
fn open(harness: &mut Harness, scope: SettingsScope) -> Vec<Command> {
    harness.intent(act(AdminChannelIntent::OpenSettings(scope)))
}

/// The panel of this place, answered.
fn opened(scope: SettingsScope, settings: &ScopeSettings) -> Harness {
    answered(tab(), scope, settings)
}

/// The same in this language, chosen outside the page.
fn opened_in(language: LanguageChoice, scope: SettingsScope, settings: &ScopeSettings) -> Harness {
    let mut harness = tab();
    harness.intent(Intent::Admin(AdminIntent::Close));
    harness.intent(Intent::SetLanguage(language));
    harness.intent(Intent::Admin(AdminIntent::Open));
    answered(harness, scope, settings)
}

fn answered(mut harness: Harness, scope: SettingsScope, settings: &ScopeSettings) -> Harness {
    open(&mut harness, scope);
    answer(&mut harness, scope, settings);
    harness
}

fn shown(harness: &Harness) -> ScopeSettingsView {
    panel(harness).channels.settings.expect("the settings")
}

fn content(harness: &Harness) -> ScopeContentView {
    shown(harness).content.expect("read")
}

/// The ten lists, or the five of a text channel.
fn who(harness: &mut Harness) -> Vec<AllowedView> {
    harness.intent(act(AdminChannelIntent::ShowPane(SettingsPane::Who)));
    match content(harness).pane {
        PaneView::Who(who) => who.everywhere.into_iter().chain(who.voice).collect(),
        PaneView::Others(_) => panic!("the lists"),
    }
}

/// The other settings, in order.
fn others(harness: &mut Harness) -> Vec<FollowedSelectView> {
    harness.intent(act(AdminChannelIntent::ShowPane(SettingsPane::Others)));
    match content(harness).pane {
        PaneView::Others(view) => [
            view.history,
            view.formatting,
            view.keep_files,
            view.keep_messages,
        ]
        .into_iter()
        .chain(view.bitrate)
        .collect(),
        PaneView::Who(_) => panic!("the other settings"),
    }
}

/// The boxes of this list, unfolded.
fn boxes(harness: &mut Harness, at: usize) -> Vec<CheckRowView> {
    let view = who(harness).swap_remove(at);
    if let Some(rows) = view.list.rows {
        return rows;
    }
    harness.intent(view.list.fold());
    who(harness).swap_remove(at).list.rows.expect("unfolded")
}

fn press(harness: &mut Harness, row: &CheckRowView) -> Vec<Command> {
    match &row.state {
        CheckState::Off(press) | CheckState::On(press) => harness.intent(press.clone()),
        CheckState::Held(why) => panic!("greyed: {why}"),
    }
}

/// The only change among these commands.
fn sent(commands: &[Command]) -> SettingsRequest {
    match commands {
        [
            Command::Request {
                server: A,
                message: ClientMessage::Settings(request),
                purpose: Purpose::Change(_),
            },
        ] => request.clone(),
        other => panic!("one change expected, got {other:?}"),
    }
}

fn set(scope: SettingsScope, value: SettingValue) -> SettingsRequest {
    SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    }
}

fn reset(scope: SettingsScope, key: SettingKey) -> SettingsRequest {
    SettingsRequest::ResetSetting {
        scope,
        key,
        confirmed: None,
    }
}

/// The three levels, each with everything set there.
fn levels() -> [SettingsScope; 3] {
    [SettingsScope::Server, of_category(JEUX), of_channel(SALON)]
}

/// F580, F583: « Tous les canaux », each category and each channel has a gear,
/// which opens its own settings and closes them.
#[test]
fn every_place_has_its_gear() {
    let mut harness = tab();
    let gears = |harness: &Harness| {
        let view = panel(harness);
        let all = view.channels.all.clone().expect("« Tous les canaux »");
        assert_eq!(all.name, "Tous les canaux");
        let categories = view.channels.groups.iter();
        let categories = categories.filter_map(|group| group.category.as_ref());
        let categories = categories.map(|category| category.gear.clone().unwrap());
        let channels = rows(&view).into_iter().map(|row| row.gear.clone().unwrap());
        let all: Vec<_> = [all.gear]
            .into_iter()
            .chain(categories)
            .chain(channels)
            .collect();
        all
    };
    let hints: Vec<String> = gears(&harness).into_iter().map(|gear| gear.hint).collect();
    assert_eq!(hints[0], "Réglages de tous les canaux");
    assert_eq!(hints[1], "Réglages de la catégorie");
    assert_eq!(hints[3], "Réglages du canal");
    assert_eq!(hints.len(), 6, "the server, two categories, three channels");
    for (place, heading) in [
        (0, ("Tous les canaux", "Réglages de départ du serveur")),
        (1, ("Jeux", "Catégorie")),
        (2, ("Vide", "Catégorie")),
        (3, ("annonces", "Canal texte · Hors catégorie")),
        (5, ("salon", "Canal vocal · Jeux")),
    ] {
        let gear = gears(&harness).swap_remove(place);
        assert!(!gear.open && !gear.own, "{heading:?}");
        harness.intent(gear.press);
        let view = shown(&harness);
        assert_eq!((view.name.as_str(), view.place.as_str()), heading);
        let open = gears(&harness);
        let opened: Vec<usize> = (0..6).filter(|at| open[*at].open).collect();
        assert_eq!(opened, [place]);
        assert_eq!(open[place].hint, "Fermer les réglages");
    }
    let gear = gears(&harness).swap_remove(5);
    harness.intent(gear.press);
    assert!(panel(&harness).channels.settings.is_none());
}

/// F612: a dot on the gear that has values of its own, and how many in its
/// tooltip, whatever the settings shown.
#[test]
fn a_dot_says_that_a_place_has_its_own_values() {
    let mut harness = tab();
    layout(&mut harness, |categories, channels| {
        categories[0].own_settings = OwnSettings::new(1).ok();
        for info in channels {
            let own = u64::from(info.id == channel(SALON)) * 2;
            info.own_settings = OwnSettings::new(own).ok();
        }
    });
    let view = panel(&harness);
    let category = view.channels.groups[1].category.clone().unwrap();
    let category = category.gear.unwrap();
    assert!(category.own);
    assert_eq!(category.hint, "Réglages de la catégorie (1 valeur propre)");
    for row in rows(&view) {
        let gear = row.gear.clone().unwrap();
        assert_eq!(gear.own, row.id == channel(SALON));
        if gear.own {
            assert_eq!(gear.hint, "Réglages du canal (2 valeurs propres)");
        }
    }
}
