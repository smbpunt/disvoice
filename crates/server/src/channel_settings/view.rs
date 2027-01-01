//! The settings of a scope as the admins read them (F611): the value that
//! applies, where it comes from, what it would follow, and which channels under
//! it do not follow it.

use disvoice_protocol::{
    ActionSetting, ActionSettings, CategoryId, ChannelAction, Followed, RoleIds, ScopeSettings,
    Setting, SettingExceptions, SettingKey, SettingState, SettingsScope, ValidationError,
};

use super::{DefaultSettings, Inherited, Level, OwnSettings, resolve};
use crate::server_info::{Layout, StoredChannel};

/// Why the settings of a scope are not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum UnknownScope {
    /// The category or the channel does not exist.
    #[error("no such category or channel")]
    NotFound,
    /// Something stored is out of the bounds of the protocol.
    #[error(transparent)]
    OutOfBounds(#[from] ValidationError),
}

/// A scope, with the settings that count for it.
struct Scoped<'a> {
    layout: &'a Layout,
    scope: SettingsScope,
    /// Itself, or the category of the channel.
    category: Option<(CategoryId, &'a OwnSettings)>,
    channel: Option<&'a StoredChannel>,
}

/// Every setting of `scope`.
pub(crate) fn settings_of(
    layout: &Layout,
    scope: SettingsScope,
) -> Result<ScopeSettings, UnknownScope> {
    let scoped = Scoped::new(layout, scope).ok_or(UnknownScope::NotFound)?;
    Ok(scoped.read()?)
}

impl<'a> Scoped<'a> {
    fn new(layout: &'a Layout, scope: SettingsScope) -> Option<Self> {
        let own = |id| {
            let category = layout.categories.iter().find(|known| known.id == id);
            category.map(|category| (id, &category.own))
        };
        let (category, channel) = match scope {
            SettingsScope::Server => (None, None),
            SettingsScope::Category { category_id } => (Some(own(category_id)?), None),
            SettingsScope::Channel { channel_id } => {
                let channel = layout
                    .channels
                    .iter()
                    .find(|known| known.id == channel_id)?;
                (channel.category_id.and_then(own), Some(channel))
            }
        };
        Some(Self {
            layout,
            scope,
            category,
            channel,
        })
    }

    fn read(&self) -> Result<ScopeSettings, ValidationError> {
        let exists = |key: SettingKey| {
            self.channel
                .is_none_or(|channel| key.exists_in(channel.channel_type))
        };
        let actions = ChannelAction::ALL.into_iter();
        let allowed = actions
            .filter(|action| exists(SettingKey::Allowed { action: *action }))
            .map(|action| ActionSetting {
                action,
                roles: self.setting(
                    SettingKey::Allowed { action },
                    (|all| all.allowed.get(action), |own| own.allowed.get(action)),
                    RoleIds::from,
                ),
            });
        let (history, formatting) = (SettingKey::History, SettingKey::Formatting);
        let bitrate = SettingKey::Bitrate;
        Ok(ScopeSettings {
            allowed: ActionSettings::new(allowed.collect())?,
            history: self.setting(history, (|all| &all.history, |own| &own.history), |v| *v),
            formatting: self.setting(
                formatting,
                (|all| &all.formatting, |own| &own.formatting),
                |value| *value,
            ),
            keep_files: self.setting(
                SettingKey::KeepFiles,
                (|all| &all.keep_files, |own| &own.keep_files),
                |value| *value,
            ),
            keep_messages: self.setting(
                SettingKey::KeepMessages,
                (|all| &all.keep_messages, |own| &own.keep_messages),
                |value| *value,
            ),
            bitrate: exists(bitrate)
                .then(|| self.setting(bitrate, (|all| &all.bitrate, |own| &own.bitrate), |v| *v)),
        })
    }

    /// The setting `key`, read by `of_server` and `of_own`, and told by `told`.
    fn setting<T: 'a, U>(
        &self,
        key: SettingKey,
        (of_server, of_own): (
            impl Fn(&'a DefaultSettings) -> &'a T,
            impl Fn(&'a OwnSettings) -> &'a Inherited<T>,
        ),
        told: impl Fn(&'a T) -> U,
    ) -> Setting<U> {
        let server = of_server(&self.layout.defaults);
        let category = self.category.map(|(_, own)| of_own(own));
        let channel = self.channel.map(|channel| of_own(&channel.own));
        let (value, level) = resolve(server, category, channel);
        let (above, above_level) = match self.scope {
            SettingsScope::Server | SettingsScope::Category { .. } => resolve(server, None, None),
            SettingsScope::Channel { .. } => resolve(server, category, None),
        };
        let above = Followed {
            value: told(above),
            from: self.place(above_level),
        };
        let own = match self.scope {
            SettingsScope::Server => true,
            SettingsScope::Category { .. } => level == Level::Category,
            SettingsScope::Channel { .. } => level == Level::Channel,
        };
        let state = if own {
            SettingState::Own {
                value: told(value),
                above: (self.scope != SettingsScope::Server).then_some(above),
            }
        } else {
            SettingState::Followed(above)
        };
        Setting {
            state,
            exceptions: self.exceptions(key),
        }
    }

    /// Scope of this level, above or at the one that is read.
    fn place(&self, level: Level) -> SettingsScope {
        match (level, self.category) {
            (Level::Category, Some((category_id, _))) => SettingsScope::Category { category_id },
            (Level::Channel, _) => self.scope,
            (Level::Server, _) | (Level::Category, None) => SettingsScope::Server,
        }
    }

    /// The channels under the scope that do not follow it for this setting: one
    /// of their own, or that of their category between them and the server.
    fn exceptions(&self, key: SettingKey) -> SettingExceptions {
        let apart = |channel: &&StoredChannel| {
            let category = channel.category_id;
            let between = || {
                let category = self
                    .layout
                    .categories
                    .iter()
                    .find(|c| Some(c.id) == category);
                category.is_some_and(|category| category.own.has(key))
            };
            key.exists_in(channel.channel_type)
                && match self.scope {
                    SettingsScope::Server => channel.own.has(key) || between(),
                    SettingsScope::Category { category_id } => {
                        category == Some(category_id) && channel.own.has(key)
                    }
                    SettingsScope::Channel { .. } => false,
                }
        };
        let mut apart = self.layout.channels.iter().filter(apart);
        match (apart.next(), apart.count()) {
            (None, _) => SettingExceptions::None,
            (Some(channel), 0) => SettingExceptions::One {
                channel_id: channel.id,
            },
            (Some(_), others) => SettingExceptions::Several {
                count: u32::try_from(others).unwrap_or(u32::MAX).saturating_add(1),
            },
        }
    }
}
