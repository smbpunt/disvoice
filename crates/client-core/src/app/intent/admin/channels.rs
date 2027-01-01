//! Actions of the "Channels" tab of the admin menu (F13, F580 to F583), the
//! settings of the server, of a category or of a channel included (F611).

use disvoice_protocol::{
    CategoryId, ChannelAction, ChannelId, RightState, RoleId, SettingKey, SettingValue,
    SettingsScope,
};

use crate::app::view::ChannelKindView;

/// Category or channel targeted by an admin action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTarget {
    /// Category.
    Category(CategoryId),
    /// Channel.
    Channel(ChannelId),
}

/// Where a dragged row is let go, named by what is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceSpot {
    /// Over everything: a channel is then outside any category.
    First,
    /// Right before this row. For a channel, before a category is the end of
    /// what is over it.
    Before(AdminTarget),
    /// Right after this row. For a channel, after a category is its first
    /// place.
    After(AdminTarget),
    /// Under everything: a channel is then in the last category.
    Last,
}

/// Arrow of the keyboard that moves a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    /// Towards the top of the list.
    Up,
    /// Towards its end.
    Down,
}

/// Part of the settings of the server, of a category or of a channel (F612).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPane {
    /// « Qui peut ? »: a list of roles for each action.
    Who,
    /// The other settings.
    Others,
}

/// Action of the "Channels" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminChannelIntent {
    /// Opens the field of a new category (F582).
    NewCategory,
    /// Closes that field, and nothing else.
    CancelCategory,
    /// Creates a category named by [`Field::NewCategory`].
    CreateCategory,
    /// Type of the next channel created.
    SetNewChannelKind(ChannelKindView),
    /// Category of the next channel created (`None`: no category).
    SetNewChannelCategory(Option<CategoryId>),
    /// Creates a channel named by [`Field::NewChannel`].
    CreateChannel,
    /// The gear: the settings of every channel, of a category or of a channel
    /// (F583, F611).
    OpenSettings(SettingsScope),
    /// Closes the settings shown.
    CloseSettings,
    /// Shows this part of the settings.
    ShowPane(SettingsPane),
    /// A row starts being dragged: what waits for a second press no longer
    /// does.
    Lift,
    /// A category, with its channels, or a channel let go there (F581).
    Drop(AdminTarget, PlaceSpot),
    /// An arrow of the keyboard on the handle of a row (F581).
    Push(AdminTarget, Arrow),
    /// Deletes a category or a channel: what the second press of its trash
    /// sends (F569).
    Delete(AdminTarget),
    /// Gives this place its own value of a setting; the server may ask for an
    /// agreement first (F609, F614).
    Set(SettingsScope, SettingValue),
    /// Ticks or unticks a role in the list of an action (F604), which becomes
    /// its own.
    SetRole(SettingsScope, ChannelAction, RoleId, RightState),
    /// Follows again what is above, for this setting (F612).
    Reset(SettingsScope, SettingKey),
    /// The same for all its settings.
    ResetAll(SettingsScope),
}
