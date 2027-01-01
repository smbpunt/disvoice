//! "Channels" tab of the administration menu on screen (F580, F582): the
//! creation line, the categories and their channels in the order of the left
//! bar, and the settings of the channel whose gear was pressed
//! ([`super::channel_settings`]).

use disvoice_protocol::{CategoryId, CategoryInfo, ChannelId, ChannelInfo};

use super::super::super::arming::ArmTarget;
use super::super::super::inline_edit::EditTarget;
use super::super::super::intent::{
    AdminChannelIntent, AdminIntent, AdminSeeAsIntent, AdminTarget, Intent, PlaceSpot, SelectId,
};
use super::super::super::model::AppModel;
use super::super::super::model::admin::moves::ChannelOrder;
use super::super::super::panels::admin::AdminPanel;
use super::super::{
    ActionView, ChannelKindView, ConfirmView, FieldView, NameView, SelectView, channels, field_view,
};
use super::channel_settings::{self, ChannelSettingsView};
use super::see_as::eye;
use crate::i18n::{AdminLabel, GestureLabel, Lang};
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
    /// Trash.
    pub delete: ConfirmView,
}

/// Gear of a row: what it opens is open, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GearView {
    /// A press closes the settings.
    Open,
    /// A press opens them.
    Closed,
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
    /// Channels outside a category, if any, then each category.
    pub groups: Vec<AdminGroupView>,
    /// Name of a new category, once its field is open.
    pub new_category: Option<FieldView>,
    /// Settings of a channel, once its gear was pressed (F583).
    pub settings: Option<ChannelSettingsView>,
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
    let settings = tab.settings.and_then(|channel| state.channel(channel));
    AdminChannelsView {
        new_channel: field_view(&tab.new_channel),
        new_kind: tab.new_kind,
        new_parent: new_parent(model, tab.new_parent, state),
        groups: groups(model, panel, state),
        new_category: tab.new_category.as_ref().map(field_view),
        settings: settings.map(|channel| channel_settings::view(model, state, channel)),
        settings_hint: state
            .may(ServerRight::Administer)
            .then(|| AdminLabel::NoChannelChosen.text(model.lang()).to_owned()),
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
        category: Some(category(model, panel.server, info)),
        channels: inside(Some(info.id)),
    });
    loose.into_iter().chain(categories).collect()
}

fn category(model: &AppModel, server: ServerId, info: &CategoryInfo) -> AdminCategoryView {
    let target = AdminTarget::Category(info.id);
    AdminCategoryView {
        id: info.id,
        name: name(model, server, target, info.name.to_string()),
        delete: delete(model, server, target, AdminLabel::DeleteCategoryHint),
    }
}

fn channel(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
    info: &ChannelInfo,
) -> AdminChannelView {
    let gear = match panel.channels.settings == Some(info.id) {
        true => GearView::Open,
        false => GearView::Closed,
    };
    let target = AdminTarget::Channel(info.id);
    AdminChannelView {
        id: info.id,
        name: name(model, panel.server, target, info.name.to_string()),
        kind: channels::kind(&info.kind),
        gear: state.may(ServerRight::Administer).then_some(gear),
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
