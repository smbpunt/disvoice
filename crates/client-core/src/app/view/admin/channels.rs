//! "Channels" tab of the administration menu on screen (F13): the creations,
//! the categories and the channels, each channel with its settings
//! ([`super::channel`]).

use disvoice_protocol::{CategoryId, ChannelId};

use super::super::super::intent::{AdminTarget, Step};
use super::super::super::model::AppModel;
use super::super::super::panels::admin::{ChannelsPanel, moved};
use super::super::{ChannelKindView, FieldView, RetentionOptionView, SelectView, field_view};
use super::channel::channel_view;
use crate::i18n::{AdminLabel, Lang};
use crate::state::ServerState;

/// Possible category of a new channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentOption {
    /// Category; `None`: outside a category.
    pub id: Option<CategoryId>,
    /// Name.
    pub name: String,
    /// Current choice.
    pub selected: bool,
}

/// Category in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Category.
    pub id: CategoryId,
    /// Name.
    pub name: String,
    /// Being renamed: the field is displayed in its place.
    pub renaming: bool,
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
    /// Name.
    pub name: String,
    /// Text or voice.
    pub kind: ChannelKindView,
    /// Its category, or "No category".
    pub category: SelectView,
    /// Bitrate of a voice channel (F26).
    pub bitrate: Option<SelectView>,
    /// History: full or since arrival (F57).
    pub history: SelectView,
    /// Access: everyone or reserved to admins (F73).
    pub audience: SelectView,
    /// Chat formatting: enabled or disabled (F199).
    pub formatting: SelectView,
    /// Who may send files: everyone, admins, nobody (F236).
    pub files: SelectView,
    /// Right to share the screen of a voice channel (F119).
    pub share: Option<SelectView>,
    /// Right to turn on one's webcam in a voice channel (F469).
    pub webcam: Option<SelectView>,
    /// Right to launch music and videos in a voice channel (F541).
    pub playback: Option<SelectView>,
    /// Files and messages kept (F258): opens their choice.
    pub retention: RetentionOptionView,
    /// Being renamed.
    pub renaming: bool,
    /// Can move up in its category.
    pub can_up: bool,
    /// Can move down in its category.
    pub can_down: bool,
}

/// "Channels" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelsView {
    /// Name of a new category.
    pub new_category: FieldView,
    /// Name of a new channel.
    pub new_channel: FieldView,
    /// Type of the new channel.
    pub new_kind: ChannelKindView,
    /// Possible categories of the new channel.
    pub parents: Vec<ParentOption>,
    /// Categories, in order.
    pub categories: Vec<AdminCategoryView>,
    /// Channels, in order.
    pub channels: Vec<AdminChannelView>,
    /// New name being typed.
    pub rename: Option<FieldView>,
}

pub(super) fn tab(
    model: &AppModel,
    panel: &ChannelsPanel,
    state: &ServerState,
) -> AdminChannelsView {
    let renaming = panel.rename.as_ref().map(|(target, _)| *target);
    AdminChannelsView {
        new_category: field_view(&panel.new_category),
        new_channel: field_view(&panel.new_channel),
        new_kind: panel.new_kind,
        parents: parents(panel, state, model.lang()),
        categories: categories(state, renaming),
        channels: state
            .channels()
            .iter()
            .map(|channel| channel_view(model, state, channel, renaming))
            .collect(),
        rename: panel.rename.as_ref().map(|(_, text)| field_view(text)),
    }
}

fn parents(panel: &ChannelsPanel, state: &ServerState, lang: Lang) -> Vec<ParentOption> {
    let loose = ParentOption {
        id: None,
        name: AdminLabel::NoCategory.text(lang).to_owned(),
        selected: panel.new_parent.is_none(),
    };
    std::iter::once(loose)
        .chain(state.categories().iter().map(|category| ParentOption {
            id: Some(category.id),
            name: category.name.to_string(),
            selected: panel.new_parent == Some(category.id),
        }))
        .collect()
}

fn categories(state: &ServerState, renaming: Option<AdminTarget>) -> Vec<AdminCategoryView> {
    let count = state.categories().len();
    state
        .categories()
        .iter()
        .enumerate()
        .map(|(index, category)| AdminCategoryView {
            id: category.id,
            name: category.name.to_string(),
            renaming: renaming == Some(AdminTarget::Category(category.id)),
            can_up: moved(index, count, Step::Down).is_some(),
            can_down: moved(index, count, Step::Up).is_some(),
        })
        .collect()
}
