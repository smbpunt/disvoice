//! Settings of the channels as they are stored (F604, F611): ten lists of
//! roles and five values, for the server, for a category or for a channel. What
//! applies to a channel, and to whom, is computed from them in one place,
//! `rights::channels`.

mod explain;
mod request;
mod view;

use disvoice_protocol::{
    Bitrate, ChannelAction, ChannelFormatting, HistoryMode, Retention, RoleId, RoleIds, SettingKey,
    SettingValue, ValidationError,
};

pub(crate) use request::handle;

/// Setting of a category or of a channel. An `enum` rather than an option: a
/// list of its own without any role is for the admins alone, it does not
/// follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Inherited<T> {
    /// That of what is above: the category, or the server.
    #[default]
    Follow,
    /// Its own.
    Own(T),
}

impl<T> Inherited<T> {
    /// Its own value, if it has one.
    pub(crate) fn own(&self) -> Option<&T> {
        match self {
            Self::Follow => None,
            Self::Own(value) => Some(value),
        }
    }
}

impl<T> From<Option<T>> for Inherited<T> {
    fn from(own: Option<T>) -> Self {
        own.map_or(Self::Follow, Self::Own)
    }
}

/// Where the value that applies to a channel is set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Level {
    /// For the whole server.
    #[default]
    Server,
    /// For its category.
    Category,
    /// For itself.
    Channel,
}

/// The value that applies, the most precise one (F611), and where it is set:
/// the only place that follows the three levels.
pub(crate) fn resolve<'a, T>(
    server: &'a T,
    category: Option<&'a Inherited<T>>,
    channel: Option<&'a Inherited<T>>,
) -> (&'a T, Level) {
    let own = |of: Option<&'a Inherited<T>>| of.and_then(Inherited::own);
    if let Some(value) = own(channel) {
        (value, Level::Channel)
    } else if let Some(value) = own(category) {
        (value, Level::Category)
    } else {
        (server, Level::Server)
    }
}

/// Roles of a list, each once, in the order of their identifiers: two lists
/// that say the same are equal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RoleList(RoleIds);

impl RoleList {
    /// These roles, each once; refused beyond the limit of the roles.
    pub(crate) fn new(roles: impl IntoIterator<Item = RoleId>) -> Result<Self, ValidationError> {
        let mut roles: Vec<RoleId> = roles.into_iter().collect();
        roles.sort();
        roles.dedup();
        RoleIds::new(roles).map(Self)
    }

    /// Its roles.
    pub(crate) fn ids(&self) -> &[RoleId] {
        self.0.as_slice()
    }
}

impl From<RoleIds> for RoleList {
    fn from(roles: RoleIds) -> Self {
        Self(roles.sorted())
    }
}

impl From<&RoleList> for RoleIds {
    fn from(list: &RoleList) -> Self {
        list.0.clone()
    }
}

/// A value for each of the ten actions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PerAction<T>([T; ChannelAction::ALL.len()]);

impl<T: Default> PerAction<T> {
    /// Each value read by `read`; the first failure stops everything.
    pub(crate) fn try_new<E>(
        mut read: impl FnMut(ChannelAction) -> Result<T, E>,
    ) -> Result<Self, E> {
        let mut values = Self::default();
        for action in ChannelAction::ALL {
            *values.get_mut(action) = read(action)?;
        }
        Ok(values)
    }
}

impl<T> PerAction<T> {
    /// The value that `of` gives to each action.
    pub(crate) fn new(of: impl FnMut(ChannelAction) -> T) -> Self {
        Self(ChannelAction::ALL.map(of))
    }

    /// That of this action.
    pub(crate) fn get(&self, action: ChannelAction) -> &T {
        // The variants are numbered from 0 in the order of `ALL`.
        &self.0[action as usize]
    }

    /// That of this action, to change it.
    pub(crate) fn get_mut(&mut self, action: ChannelAction) -> &mut T {
        &mut self.0[action as usize]
    }

    /// Each action with its value.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ChannelAction, &T)> {
        ChannelAction::ALL.into_iter().zip(&self.0)
    }
}

/// Values of the server, that everything follows. The configuration file, where
/// a role has a name, has lists of its own: `L`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DefaultSettings<L = RoleList> {
    /// Who does what.
    pub(crate) allowed: PerAction<L>,
    /// Whole history, or since the arrival (F53).
    pub(crate) history: HistoryMode,
    /// Formatting of the chat (F199).
    pub(crate) formatting: ChannelFormatting,
    /// How long the files are kept (F258).
    pub(crate) keep_files: Retention,
    /// How long the messages are kept (F258).
    pub(crate) keep_messages: Retention,
    /// Bitrate of the voice channels (F26).
    pub(crate) bitrate: Bitrate,
}

/// Nothing allowed but to the admins: what a server that could not be read
/// yet allows.
impl Default for DefaultSettings {
    fn default() -> Self {
        Self {
            allowed: PerAction::default(),
            history: HistoryMode::default(),
            formatting: ChannelFormatting::default(),
            keep_files: Retention::default(),
            keep_messages: Retention::default(),
            bitrate: Bitrate::DEFAULT,
        }
    }
}

impl DefaultSettings {
    /// Changes a value.
    pub(crate) fn set(&mut self, value: SettingValue) {
        match value {
            SettingValue::Allowed { action, roles } => {
                *self.allowed.get_mut(action) = roles.into();
            }
            SettingValue::History { history } => self.history = history,
            SettingValue::Formatting { formatting } => self.formatting = formatting,
            SettingValue::KeepFiles { keep_files } => self.keep_files = keep_files,
            SettingValue::KeepMessages { keep_messages } => self.keep_messages = keep_messages,
            SettingValue::Bitrate { bitrate } => self.bitrate = bitrate,
        }
    }
}

impl<L> DefaultSettings<L> {
    /// The same values, each list read by `read`.
    pub(crate) fn with_lists<M: Default, E>(
        &self,
        mut read: impl FnMut(&L) -> Result<M, E>,
    ) -> Result<DefaultSettings<M>, E> {
        Ok(DefaultSettings {
            allowed: PerAction::try_new(|action| read(self.allowed.get(action)))?,
            history: self.history,
            formatting: self.formatting,
            keep_files: self.keep_files,
            keep_messages: self.keep_messages,
            bitrate: self.bitrate,
        })
    }
}

/// Settings of a category or of a channel. A new one follows everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnSettings<L = RoleList> {
    /// Who does what.
    pub(crate) allowed: PerAction<Inherited<L>>,
    /// Whole history, or since the arrival (F53).
    pub(crate) history: Inherited<HistoryMode>,
    /// Formatting of the chat (F199).
    pub(crate) formatting: Inherited<ChannelFormatting>,
    /// How long the files are kept (F258).
    pub(crate) keep_files: Inherited<Retention>,
    /// How long the messages are kept (F258).
    pub(crate) keep_messages: Inherited<Retention>,
    /// Bitrate of the voice channels (F26).
    pub(crate) bitrate: Inherited<Bitrate>,
}

impl<L> Default for OwnSettings<L> {
    fn default() -> Self {
        Self {
            allowed: PerAction::new(|_| Inherited::Follow),
            history: Inherited::Follow,
            formatting: Inherited::Follow,
            keep_files: Inherited::Follow,
            keep_messages: Inherited::Follow,
            bitrate: Inherited::Follow,
        }
    }
}

impl<L> OwnSettings<L> {
    /// The same values, each list of its own read by `read`.
    pub(crate) fn with_lists<M, E>(
        &self,
        mut read: impl FnMut(&L) -> Result<M, E>,
    ) -> Result<OwnSettings<M>, E> {
        let allowed = PerAction::try_new(|action| {
            let own = self.allowed.get(action).own();
            own.map(&mut read).transpose().map(Inherited::from)
        })?;
        Ok(OwnSettings {
            allowed,
            history: self.history,
            formatting: self.formatting,
            keep_files: self.keep_files,
            keep_messages: self.keep_messages,
            bitrate: self.bitrate,
        })
    }
}

impl OwnSettings {
    /// Gives it this value of its own.
    pub(crate) fn set(&mut self, value: SettingValue) {
        match value {
            SettingValue::Allowed { action, roles } => {
                *self.allowed.get_mut(action) = Inherited::Own(roles.into());
            }
            SettingValue::History { history } => self.history = Inherited::Own(history),
            SettingValue::Formatting { formatting } => {
                self.formatting = Inherited::Own(formatting);
            }
            SettingValue::KeepFiles { keep_files } => self.keep_files = Inherited::Own(keep_files),
            SettingValue::KeepMessages { keep_messages } => {
                self.keep_messages = Inherited::Own(keep_messages);
            }
            SettingValue::Bitrate { bitrate } => self.bitrate = Inherited::Own(bitrate),
        }
    }
}

impl<L> OwnSettings<L> {
    /// Makes it follow what is above for this setting.
    pub(crate) fn reset(&mut self, key: SettingKey) {
        match key {
            SettingKey::Allowed { action } => *self.allowed.get_mut(action) = Inherited::Follow,
            SettingKey::History => self.history = Inherited::Follow,
            SettingKey::Formatting => self.formatting = Inherited::Follow,
            SettingKey::KeepFiles => self.keep_files = Inherited::Follow,
            SettingKey::KeepMessages => self.keep_messages = Inherited::Follow,
            SettingKey::Bitrate => self.bitrate = Inherited::Follow,
        }
    }

    /// Has it a value of its own for this setting?
    pub(crate) fn has(&self, key: SettingKey) -> bool {
        match key {
            SettingKey::Allowed { action } => self.allowed.get(action).own().is_some(),
            SettingKey::History => self.history.own().is_some(),
            SettingKey::Formatting => self.formatting.own().is_some(),
            SettingKey::KeepFiles => self.keep_files.own().is_some(),
            SettingKey::KeepMessages => self.keep_messages.own().is_some(),
            SettingKey::Bitrate => self.bitrate.own().is_some(),
        }
    }

    /// How many values of its own it has.
    pub(crate) fn count(&self) -> usize {
        SettingKey::all().filter(|key| self.has(*key)).count()
    }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
