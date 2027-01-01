//! Settings of the channels: those of the server, in `[defaults]`, and those of
//! a category or of a channel, where an absent key follows what is above
//! (F604, F611).

use disvoice_protocol::{ChannelType, SettingKey};
use toml_edit::Item;

use super::super::document::{ChannelSettings, NamedDefaults, NamedOwn};
use super::super::vocabulary as word;
use super::ParseError;
use super::fields::{Fields, FromItem, convert};
use crate::channel_settings::{DefaultSettings, Inherited, OwnSettings, PerAction};

/// `[defaults]` section: every key is required. Without one, nothing says who
/// does what, and nothing is opened by guess.
pub(super) fn defaults(root: &Fields) -> Result<NamedDefaults, ParseError> {
    let table = root.required_table(word::DEFAULTS)?;
    let fields = Fields::new(root.text(), table, word::SETTING_KEYS)?;
    Ok(DefaultSettings {
        allowed: PerAction::try_new(|action| fields.required(word::action_key(action), convert))?,
        history: fields.required(word::HISTORY, convert)?,
        formatting: fields.required(word::FORMATTING, convert)?,
        keep_files: fields.required(word::KEEP_FILES, convert)?,
        keep_messages: fields.required(word::KEEP_MESSAGES, convert)?,
        bitrate: fields.required(word::BITRATE, convert)?,
    })
}

/// Settings of a category or of a channel. A list written empty is its own, for
/// the admins alone.
pub(super) fn own(fields: &Fields) -> Result<NamedOwn, ParseError> {
    fn read<T: FromItem>(fields: &Fields, key: &'static str) -> Result<Inherited<T>, ParseError> {
        let own = fields.optional(key, |item: &Item| convert::<T>(item))?;
        Ok(own.into())
    }
    Ok(OwnSettings {
        allowed: PerAction::try_new(|action| read(fields, word::action_key(action)))?,
        history: read(fields, word::HISTORY)?,
        formatting: read(fields, word::FORMATTING)?,
        keep_files: read(fields, word::KEEP_FILES)?,
        keep_messages: read(fields, word::KEEP_MESSAGES)?,
        bitrate: read(fields, word::BITRATE)?,
    })
}

/// Type and settings of a channel; a text channel has none of those of the
/// voice.
pub(super) fn channel(fields: &Fields) -> Result<ChannelSettings, ParseError> {
    let channel_type = fields.required(word::TYPE, convert::<ChannelType>)?;
    let own = own(fields)?;
    let mut keys = SettingKey::all();
    match keys.find(|key| own.has(*key) && !key.exists_in(channel_type)) {
        Some(key) => {
            Err(fields.invalid(word::setting_key(key), "un canal texte n'a pas ce réglage"))
        }
        None => Ok(ChannelSettings { channel_type, own }),
    }
}
