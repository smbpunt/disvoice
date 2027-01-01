//! "Channels" tab of the administration menu on screen (F580, F582): the
//! creation line, the categories and their channels in the order of the left
//! bar, and the settings whose gear was pressed
//! ([`super::scope_settings`]).

use disvoice_protocol::{
    CategoryId, CategoryInfo, ChannelId, ChannelInfo, OwnSettings, SettingsScope,
};

use super::super::super::arming::ArmTarget;
use super::super::super::inline_edit::EditTarget;
use super::super::super::intent::{
    AdminChannelIntent, AdminIntent, AdminSeeAsIntent, AdminTarget, Intent, PlaceSpot, SelectId,
};
use super::super::super::model::AppModel;
use super::super::super::model::admin::moves::ChannelOrder;
use super::super::super::panels::admin::{AdminPanel, ScopePanel};
use super::super::{
    ActionView, ChannelKindView, ConfirmView, FieldView, NameView, SelectView, channels, field_view,
};
use super::scope_settings::{self, ScopeSettingsView};
use super::see_as::eye;
use crate::i18n::{AdminLabel, GestureLabel, Lang, ScopeLabel, ScopeText};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// Category in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Category.
    pub id: CategoryId,
    /// Name and pencil.
    pub name: NameView,
    /// Its gear, for the admins (F601).
    pub gear: Option<GearView>,
    /// Trash.
    pub delete: ConfirmView,
}

/// « Tous les canaux », over the list (F580).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllChannelsView {
    /// Its name.
    pub name: String,
    /// Its gear.
    pub gear: GearView,
}

/// Gear of a row: what it opens is open, or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GearView {
    /// Are the settings open?
    pub open: bool,
    /// Has this place values of its own? A dot says so (F612).
    pub own: bool,
    /// Tooltip.
    pub hint: String,
    /// Opens the settings, or closes them.
    pub press: Intent,
}

/// Channel in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelView {
    /// Channel.
    pub id: ChannelId,
    /// Name and pencil.
    pub name: NameView,
    /// Text or voice.
    pub kind: ChannelKindView,
    /// Its gear, for the admins (F601): its settings are open, or not (F583).
    pub gear: Option<GearView>,
    /// « Voir comme », in this channel (F610).
    pub see_as: Option<ActionView>,
    /// Trash.
    pub delete: ConfirmView,
}

/// A category and its channels, as in the left bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminGroupView {
    /// Category; `None`: the channels outside any.
    pub category: Option<AdminCategoryView>,
    /// Its channels, in order.
    pub channels: Vec<AdminChannelView>,
}

/// "Channels" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelsView {
    /// Name of a new channel.
    pub new_channel: FieldView,
    /// Type of the new channel.
    pub new_kind: ChannelKindView,
    /// Category of the new channel.
    pub new_parent: SelectView,
    /// « Tous les canaux », for the admins (F580, F601).
    pub all: Option<AllChannelsView>,
    /// Channels outside a category, if any, then each category.
    pub groups: Vec<AdminGroupView>,
    /// Name of a new category, once its field is open.
    pub new_category: Option<FieldView>,
    /// Settings of the server, of a category or of a channel, once its gear
    /// was pressed (F583, F611).
    pub settings: Option<ScopeSettingsView>,
    /// What their column says while there are none; `None`: they are not for
    /// me, and have no column (F601).
    pub settings_hint: Option<String>,
}

impl AdminChannelsView {
    /// Would `moved`, let go at `spot`, change place (F581)?
    pub fn moves(&self, moved: AdminTarget, spot: PlaceSpot) -> bool {
        let categories = self
            .groups
            .iter()
            .filter_map(|group| group.category.as_ref());
        let channels = self.groups.iter().flat_map(|group| {
            let category = group.category.as_ref().map(|category| category.id);
            let channels = group.channels.iter();
            channels.map(move |channel| (channel.id, category))
        });
        let order = ChannelOrder::new(categories.map(|category| category.id), channels);
        order.dropped(moved, spot).is_some()
    }
}

pub(super) fn tab(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> AdminChannelsView {
    let tab = &panel.channels;
    let lang = model.lang();
    AdminChannelsView {
        new_channel: field_view(&tab.new_channel),
        new_kind: tab.new_kind,
        new_parent: new_parent(model, tab.new_parent, state),
        all: gear(panel, state, (SettingsScope::Server, None), lang).map(|gear| AllChannelsView {
            name: ScopeLabel::AllChannels.text(lang).to_owned(),
            gear,
        }),
        groups: groups(model, panel, state),
        new_category: tab.new_category.as_ref().map(field_view),
        settings: scope_settings::view(model, panel, state),
        settings_hint: state
            .may(ServerRight::Administer)
            .then(|| AdminLabel::NoChannelChosen.text(lang).to_owned()),
    }
}

/// The channels outside a category first, then each category, even empty
/// (F580): the order of the left bar.
fn groups(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> Vec<AdminGroupView> {
    let inside = |category: Option<CategoryId>| -> Vec<AdminChannelView> {
        let channels = state.channels().iter();
        let siblings = channels.filter(|channel| channel.category_id == category);
        siblings
            .map(|info| channel(model, panel, state, info))
            .collect()
    };
    let loose = Some(inside(None)).filter(|channels| !channels.is_empty());
    let loose = loose.map(|channels| AdminGroupView {
        category: None,
        channels,
    });
    let categories = state.categories().iter().map(|info| AdminGroupView {
        category: Some(category(model, panel, state, info)),
        channels: inside(Some(info.id)),
    });
    loose.into_iter().chain(categories).collect()
}

/// The gear of a place, which has so many values of its own; for the admins.
fn gear(
    panel: &AdminPanel,
    state: &ServerState,
    (scope, own): (SettingsScope, Option<OwnSettings>),
    lang: Lang,
) -> Option<GearView> {
    if !state.may(ServerRight::Administer) {
        return None;
    }
    let open = panel.channels.settings.as_ref().map(ScopePanel::scope) == Some(scope);
    let own = own.map_or(0, OwnSettings::get);
    let hint = match scope {
        SettingsScope::Server => ScopeLabel::ServerGear.text(lang),
        SettingsScope::Category { .. } => ScopeLabel::CategoryGear.text(lang),
        SettingsScope::Channel { .. } => AdminLabel::ChannelSettings.text(lang),
    };
    let press = match open {
        true => AdminChannelIntent::CloseSettings,
        false => AdminChannelIntent::OpenSettings(scope),
    };
    Some(GearView {
        open,
        own: own > 0,
        hint: match own {
            _ if open => AdminLabel::CloseSettings.text(lang).to_owned(),
            0 => hint.to_owned(),
            own => ScopeText::GearWithOwn(hint.to_owned(), own).text(lang),
        },
        press: Intent::Admin(AdminIntent::Channels(press)),
    })
}

fn category(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
    info: &CategoryInfo,
) -> AdminCategoryView {
    let target = AdminTarget::Category(info.id);
    let (server, scope) = (
        panel.server,
        SettingsScope::Category {
            category_id: info.id,
        },
    );
    AdminCategoryView {
        id: info.id,
        name: name(model, server, target, info.name.to_string()),
        gear: gear(panel, state, (scope, info.own_settings), model.lang()),
        delete: delete(model, server, target, AdminLabel::DeleteCategoryHint),
    }
}

fn channel(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
    info: &ChannelInfo,
) -> AdminChannelView {
    let scope = SettingsScope::Channel {
        channel_id: info.id,
    };
    let target = AdminTarget::Channel(info.id);
    AdminChannelView {
        id: info.id,
        name: name(model, panel.server, target, info.name.to_string()),
        kind: channels::kind(&info.kind),
        gear: gear(panel, state, (scope, info.own_settings), model.lang()),
        see_as: eye(state, AdminSeeAsIntent::Channel(info.id), model.lang()),
        delete: delete(model, panel.server, target, AdminLabel::DeleteChannelHint),
    }
}

fn name(model: &AppModel, server: ServerId, target: AdminTarget, name: String) -> NameView {
    let hint = AdminLabel::RenameHint.text(model.lang()).to_owned();
    model.name_view(name, EditTarget::Place(server, target), Some(hint))
}

fn delete(
    model: &AppModel,
    server: ServerId,
    target: AdminTarget,
    hint: AdminLabel,
) -> ConfirmView {
    let lang = model.lang();
    let question = GestureLabel::DeleteQuestion.text(lang);
    let texts = ("", question, hint.text(lang));
    model.confirm_view(ArmTarget::Place(server, target), texts)
}

/// Category of the channel to create, or none; one that is gone counts as
/// none.
fn new_parent(model: &AppModel, chosen: Option<CategoryId>, state: &ServerState) -> SelectView {
    let lang = model.lang();
    let categories = state.categories();
    let chosen = chosen.filter(|id| categories.iter().any(|category| category.id == *id));
    model.select(
        SelectId::new("new-channel-category"),
        AdminLabel::CategoryTitle.text(lang),
        &chosen,
        std::iter::once(None).chain(categories.iter().map(|category| Some(category.id))),
        |choice| category_name(state, *choice, lang),
        |choice| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetNewChannelCategory(choice),
            ))
        },
    )
}

/// Name of a category, or "No category".
pub(super) fn category_name(
    state: &ServerState,
    category: Option<CategoryId>,
    lang: Lang,
) -> String {
    let mut categories = state.categories().iter();
    categories
        .find(|info| Some(info.id) == category)
        .map_or_else(
            || AdminLabel::NoCategory.text(lang).to_owned(),
            |info| info.name.to_string(),
        )
}
