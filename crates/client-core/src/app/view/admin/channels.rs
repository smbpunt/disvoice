//! "Channels" tab of the administration menu on screen (F580, F582): the
//! creation line, the categories and their channels in the order of the left
//! bar, and the settings of the channel whose gear was pressed
//! ([`super::channel_settings`]).

use disvoice_protocol::{CategoryId, CategoryInfo, ChannelId, ChannelInfo};

use super::super::super::arming::ArmTarget;
use super::super::super::inline_edit::EditTarget;
use super::super::super::intent::{
    AdminChannelIntent, AdminIntent, AdminTarget, Intent, SelectId, Step,
};
use super::super::super::model::AppModel;
use super::super::super::panels::admin::{AdminPanel, moved};
use super::super::{
    ChannelKindView, ConfirmView, FieldView, NameView, SelectView, channels, field_view,
};
use super::channel_settings::{self, ChannelSettingsView};
use crate::i18n::{AdminLabel, GestureLabel, Lang};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Category in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Category.
    pub id: CategoryId,
    /// Name and pencil.
    pub name: NameView,
    /// Trash.
    pub delete: ConfirmView,
    /// Can move up.
    pub can_up: bool,
    /// Can move down.
    pub can_down: bool,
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
    /// Its settings are open (F583).
    pub open: bool,
    /// Trash.
    pub delete: ConfirmView,
    /// Can move up in its category.
    pub can_up: bool,
    /// Can move down in its category.
    pub can_down: bool,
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
        settings: settings.map(|channel| channel_settings::view(model, panel, state, channel)),
    }
}

/// The channels outside a category first, then each category, even empty
/// (F580): the order of the left bar.
fn groups(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> Vec<AdminGroupView> {
    let inside = |category: Option<CategoryId>| -> Vec<AdminChannelView> {
        let channels = state.channels().iter();
        let siblings: Vec<_> = channels
            .filter(|channel| channel.category_id == category)
            .collect();
        let count = siblings.len();
        let rows = siblings.into_iter().enumerate();
        rows.map(|(index, info)| channel(model, panel, info, (index, count)))
            .collect()
    };
    let loose = Some(inside(None)).filter(|channels| !channels.is_empty());
    let loose = loose.map(|channels| AdminGroupView {
        category: None,
        channels,
    });
    let count = state.categories().len();
    let categories = state.categories().iter().enumerate();
    let categories = categories.map(|(index, info)| AdminGroupView {
        category: Some(category(model, panel.server, info, (index, count))),
        channels: inside(Some(info.id)),
    });
    loose.into_iter().chain(categories).collect()
}

fn category(
    model: &AppModel,
    server: ServerId,
    info: &CategoryInfo,
    (index, count): (usize, usize),
) -> AdminCategoryView {
    let target = AdminTarget::Category(info.id);
    AdminCategoryView {
        id: info.id,
        name: name(model, server, target, info.name.to_string()),
        delete: delete(model, server, target, AdminLabel::DeleteCategoryHint),
        can_up: moved(index, count, Step::Down).is_some(),
        can_down: moved(index, count, Step::Up).is_some(),
    }
}

fn channel(
    model: &AppModel,
    panel: &AdminPanel,
    info: &ChannelInfo,
    (index, count): (usize, usize),
) -> AdminChannelView {
    let target = AdminTarget::Channel(info.id);
    AdminChannelView {
        id: info.id,
        name: name(model, panel.server, target, info.name.to_string()),
        kind: channels::kind(&info.kind),
        open: panel.channels.settings == Some(info.id),
        delete: delete(model, panel.server, target, AdminLabel::DeleteChannelHint),
        can_up: moved(index, count, Step::Down).is_some(),
        can_down: moved(index, count, Step::Up).is_some(),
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

/// Category of the channel to create.
fn new_parent(model: &AppModel, chosen: Option<CategoryId>, state: &ServerState) -> SelectView {
    category_select(
        model,
        SelectId::new("new-channel-category"),
        chosen,
        state,
        AdminChannelIntent::SetNewChannelCategory,
    )
}

/// A choice among the categories, or none of them; one that is gone counts
/// as none.
pub(super) fn category_select(
    model: &AppModel,
    id: SelectId,
    chosen: Option<CategoryId>,
    state: &ServerState,
    action: impl Fn(Option<CategoryId>) -> AdminChannelIntent,
) -> SelectView {
    let lang = model.lang();
    let categories = state.categories();
    let chosen = chosen.filter(|id| categories.iter().any(|category| category.id == *id));
    model.select(
        id,
        AdminLabel::CategoryTitle.text(lang),
        &chosen,
        std::iter::once(None).chain(categories.iter().map(|category| Some(category.id))),
        |choice| category_name(state, *choice, lang),
        |choice| Intent::Admin(AdminIntent::Channels(action(choice))),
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
