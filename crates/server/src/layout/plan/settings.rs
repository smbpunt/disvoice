//! Settings of the server, of a category or of a channel (F604, F611).

use disvoice_protocol::{SettingKey, SettingValue, SettingsScope};

use super::{LayoutError, Step, find_category, find_channel};
use crate::channel_settings::OwnSettings;
use crate::server_info::{Layout, StoredCategory, StoredChannel};

/// Gives `scope` a value of its own.
pub(super) fn set_setting(
    layout: &Layout,
    scope: SettingsScope,
    value: SettingValue,
) -> Result<Vec<Step>, LayoutError> {
    if scope == SettingsScope::Server {
        let mut defaults = layout.defaults.clone();
        defaults.set(value);
        return Ok(vec![Step::SaveDefaults(Box::new(defaults))]);
    }
    if !exists(layout, scope, value.key())? {
        return Err(LayoutError::NotVoice);
    }
    change(layout, scope, |own| own.set(value))
}

/// Makes `scope` follow what is above it for this setting.
pub(super) fn reset_setting(
    layout: &Layout,
    scope: SettingsScope,
    key: SettingKey,
) -> Result<Vec<Step>, LayoutError> {
    if !exists(layout, scope, key)? {
        return Err(LayoutError::NotVoice);
    }
    change(layout, scope, |own| own.reset(key))
}

/// Makes `scope` follow what is above it for everything.
pub(super) fn reset_every(layout: &Layout, scope: SettingsScope) -> Result<Vec<Step>, LayoutError> {
    change(layout, scope, |own| *own = OwnSettings::default())
}

/// Does the setting exist there? A category has those of the voice too, even
/// without a voice channel.
fn exists(layout: &Layout, scope: SettingsScope, key: SettingKey) -> Result<bool, LayoutError> {
    Ok(match scope {
        SettingsScope::Server | SettingsScope::Category { .. } => true,
        SettingsScope::Channel { channel_id } => {
            key.exists_in(find_channel(layout, channel_id)?.channel_type)
        }
    })
}

fn change(
    layout: &Layout,
    scope: SettingsScope,
    change: impl FnOnce(&mut OwnSettings),
) -> Result<Vec<Step>, LayoutError> {
    Ok(vec![match scope {
        SettingsScope::Server => return Err(LayoutError::NothingAbove),
        SettingsScope::Category { category_id } => {
            let mut category: StoredCategory = find_category(layout, category_id)?.clone();
            change(&mut category.own);
            Step::SaveCategories(vec![category])
        }
        SettingsScope::Channel { channel_id } => {
            let mut channel: StoredChannel = find_channel(layout, channel_id)?.clone();
            change(&mut channel.own);
            Step::SaveChannels(vec![channel])
        }
    }])
}
