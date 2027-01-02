//! Settings of the server, of the categories and of the channels (migration
//! 0030): five columns in the table of each, and the lists of roles apart.

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryId, ChannelAction, ChannelFormatting, ChannelId, HistoryMode, Retention,
    RoleId,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{SqliteStore, decode, id_from_sql};
use crate::channel_settings::{DefaultSettings, Inherited, OwnSettings, PerAction, RoleList};
use crate::layout::DefaultsWriter;
use crate::storage::StoreError;

/// History as written in the columns `history`.
fn history_to_sql(history: HistoryMode) -> &'static str {
    match history {
        HistoryMode::Full => "full",
        HistoryMode::SinceJoin | HistoryMode::Unknown => "since_join",
    }
}

fn history_from_sql(text: &str) -> Result<HistoryMode, StoreError> {
    match text {
        "full" => Ok(HistoryMode::Full),
        "since_join" => Ok(HistoryMode::SinceJoin),
        other => Err(StoreError::Corrupt(format!("unknown history: {other}"))),
    }
}

/// Formatting as written in the columns `formatting`.
fn formatting_to_sql(formatting: ChannelFormatting) -> &'static str {
    match formatting {
        ChannelFormatting::Enabled => "enabled",
        ChannelFormatting::Disabled => "disabled",
    }
}

fn formatting_from_sql(text: &str) -> Result<ChannelFormatting, StoreError> {
    match text {
        "enabled" => Ok(ChannelFormatting::Enabled),
        "disabled" => Ok(ChannelFormatting::Disabled),
        other => Err(StoreError::Corrupt(format!("unknown formatting: {other}"))),
    }
}

/// Retention as written in the columns `keep_files` and `keep_messages`.
pub(super) fn retention_to_sql(retention: Retention) -> &'static str {
    match retention {
        Retention::Forever | Retention::Unknown => "forever",
        Retention::Days7 => "days_7",
        Retention::Days30 => "days_30",
        Retention::Days90 => "days_90",
        Retention::Days365 => "days_365",
    }
}

pub(super) fn retention_from_sql(text: &str) -> Result<Retention, StoreError> {
    match text {
        "forever" => Ok(Retention::Forever),
        "days_7" => Ok(Retention::Days7),
        "days_30" => Ok(Retention::Days30),
        "days_90" => Ok(Retention::Days90),
        "days_365" => Ok(Retention::Days365),
        other => Err(StoreError::Corrupt(format!("unknown retention: {other}"))),
    }
}

/// Action as written in `permission_lists.action`.
fn action_to_sql(action: ChannelAction) -> &'static str {
    match action {
        ChannelAction::View => "view",
        ChannelAction::Write => "write",
        ChannelAction::React => "react",
        ChannelAction::SendFiles => "send_files",
        ChannelAction::MentionEveryone => "mention_everyone",
        ChannelAction::Speak => "speak",
        ChannelAction::Share => "share",
        ChannelAction::Webcam => "webcam",
        ChannelAction::Launch => "launch",
        ChannelAction::Control => "control",
    }
}

fn action_from_sql(text: &str) -> Result<ChannelAction, StoreError> {
    let mut actions = ChannelAction::ALL.into_iter();
    actions
        .find(|action| action_to_sql(*action) == text)
        .ok_or_else(|| StoreError::Corrupt(format!("unknown action: {text}")))
}

/// Columns of the settings of a category or of a channel: history, formatting,
/// retentions, bitrate. NULL follows what is above.
pub(super) struct OwnColumns {
    texts: [Option<String>; 4],
    bitrate: Option<u32>,
}

/// Those of a row, read from the column `first`.
pub(super) fn own_columns(row: &Row<'_>, first: usize) -> rusqlite::Result<OwnColumns> {
    Ok(OwnColumns {
        texts: [
            row.get(first)?,
            row.get(first + 1)?,
            row.get(first + 2)?,
            row.get(first + 3)?,
        ],
        bitrate: row.get(first + 4)?,
    })
}

/// The lists that a scope has.
pub(super) type Lists = PerAction<Inherited<RoleList>>;

impl OwnColumns {
    /// These settings, with the lists of the same scope.
    pub(super) fn with(self, lists: Option<Lists>) -> Result<OwnSettings, StoreError> {
        fn read<T>(
            text: Option<String>,
            read: fn(&str) -> Result<T, StoreError>,
        ) -> Result<Inherited<T>, StoreError> {
            Ok(text.as_deref().map(read).transpose()?.into())
        }
        let [history, formatting, keep_files, keep_messages] = self.texts;
        let bitrate = self.bitrate.map(|kbps| decode(Bitrate::from_kbps(kbps)));
        Ok(OwnSettings {
            allowed: lists.unwrap_or_default(),
            history: read(history, history_from_sql)?,
            formatting: read(formatting, formatting_from_sql)?,
            keep_files: read(keep_files, retention_from_sql)?,
            keep_messages: read(keep_messages, retention_from_sql)?,
            bitrate: bitrate.transpose()?.into(),
        })
    }
}

/// Every list, by scope.
#[derive(Default)]
pub(super) struct PermissionLists {
    pub(super) server: Lists,
    pub(super) categories: HashMap<CategoryId, Lists>,
    pub(super) channels: HashMap<ChannelId, Lists>,
}

/// What has settings of its own; without one, a list is that of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    Category(i64),
    Channel(i64),
}

/// Row of a list: its identifier, its category or its channel, its action.
type ListRow = (i64, Option<i64>, Option<i64>, String);

impl SqliteStore {
    pub(super) fn permission_lists(&self) -> Result<PermissionLists, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT list_id, role_id FROM permission_list_roles")?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get(1)?)))?;
        let mut members: HashMap<i64, Vec<RoleId>> = HashMap::new();
        for row in rows {
            let (list, role) = row?;
            members.entry(list).or_default().push(id_from_sql(role)?);
        }
        let mut statement = self
            .connection
            .prepare_cached("SELECT id, category_id, channel_id, action FROM permission_lists")?;
        let rows = statement.query_map([], |row| {
            let row: ListRow = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            Ok(row)
        })?;
        let mut lists = PermissionLists::default();
        for row in rows {
            let (id, category, channel, action) = row?;
            let scope = match (category, channel) {
                (Some(id), _) => lists.categories.entry(id_from_sql(id)?).or_default(),
                (None, Some(id)) => lists.channels.entry(id_from_sql(id)?).or_default(),
                (None, None) => &mut lists.server,
            };
            // No role left, and the list stays: for the admins alone (X196).
            let roles = members.remove(&id).unwrap_or_default();
            let roles = decode(RoleList::new(roles))?;
            *scope.get_mut(action_from_sql(&action)?) = Inherited::Own(roles);
        }
        Ok(lists)
    }

    /// Settings of the server. A list that is missing allows nothing but to the
    /// admins; before the first start, when only the lists exist, the values are
    /// those of a new server.
    pub(super) fn default_settings(&self, lists: Lists) -> Result<DefaultSettings, StoreError> {
        let row: Option<([String; 4], u32)> = self
            .connection
            .prepare_cached(
                "SELECT default_history, default_formatting, default_keep_files,
                        default_keep_messages, default_bitrate_kbps
                 FROM settings WHERE id = 1",
            )?
            .query_row([], |row| {
                let texts = [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?];
                Ok((texts, row.get(4)?))
            })
            .optional()?;
        let allowed = PerAction::new(|action| lists.get(action).own().cloned().unwrap_or_default());
        let Some(([history, formatting, keep_files, keep_messages], bitrate)) = row else {
            return Ok(DefaultSettings {
                allowed,
                ..DefaultSettings::default()
            });
        };
        Ok(DefaultSettings {
            allowed,
            history: history_from_sql(&history)?,
            formatting: formatting_from_sql(&formatting)?,
            keep_files: retention_from_sql(&keep_files)?,
            keep_messages: retention_from_sql(&keep_messages)?,
            bitrate: decode(Bitrate::from_kbps(bitrate))?,
        })
    }
}

/// Replaces the lists of `owner`, or of the server: those of `lists`, and no other.
fn save_lists<'a>(
    connection: &Connection,
    owner: Option<Owner>,
    lists: impl Iterator<Item = (ChannelAction, &'a RoleList)>,
) -> Result<(), StoreError> {
    let (category, channel) = match owner {
        Some(Owner::Category(id)) => (Some(id), None),
        Some(Owner::Channel(id)) => (None, Some(id)),
        None => (None, None),
    };
    connection
        .prepare_cached(
            "DELETE FROM permission_lists WHERE category_id IS ?1 AND channel_id IS ?2",
        )?
        .execute(params![category, channel])?;
    for (action, roles) in lists {
        connection
            .prepare_cached(
                "INSERT INTO permission_lists (category_id, channel_id, action)
                 VALUES (?1, ?2, ?3)",
            )?
            .execute(params![category, channel, action_to_sql(action)])?;
        let list = connection.last_insert_rowid();
        for role in roles.ids() {
            connection
                .prepare_cached(
                    "INSERT INTO permission_list_roles (list_id, role_id) VALUES (?1, ?2)",
                )?
                .execute(params![list, super::id_to_sql(*role)?])?;
        }
    }
    Ok(())
}

/// The lists of its own that `settings` has.
fn own_lists(settings: &OwnSettings) -> impl Iterator<Item = (ChannelAction, &RoleList)> {
    let lists = settings.allowed.iter();
    lists.filter_map(|(action, list)| Some((action, list.own()?)))
}

/// Writes the five columns of a category or of a channel, and its lists.
pub(super) fn save_own(
    connection: &Connection,
    owner: Owner,
    own: &OwnSettings,
) -> Result<(), StoreError> {
    let (sql, id) = match owner {
        Owner::Category(id) => (
            "UPDATE categories SET history = ?2, formatting = ?3, keep_files = ?4,
             keep_messages = ?5, own_bitrate_kbps = ?6 WHERE id = ?1",
            id,
        ),
        Owner::Channel(id) => (
            "UPDATE channels SET history = ?2, formatting = ?3, keep_files = ?4,
             keep_messages = ?5, own_bitrate_kbps = ?6 WHERE id = ?1",
            id,
        ),
    };
    connection.prepare_cached(sql)?.execute(params![
        id,
        own.history.own().map(|value| history_to_sql(*value)),
        own.formatting.own().map(|value| formatting_to_sql(*value)),
        own.keep_files.own().map(|value| retention_to_sql(*value)),
        own.keep_messages
            .own()
            .map(|value| retention_to_sql(*value)),
        own.bitrate.own().map(|value| value.kbps()),
    ])?;
    save_lists(connection, Some(owner), own_lists(own))
}

impl DefaultsWriter for SqliteStore {
    fn save_defaults(&mut self, defaults: &DefaultSettings) -> Result<(), StoreError> {
        // Savepoint: it nests in the transaction of the caller, if any.
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "UPDATE settings SET default_history = ?1, default_formatting = ?2,
             default_keep_files = ?3, default_keep_messages = ?4, default_bitrate_kbps = ?5
             WHERE id = 1",
            params![
                history_to_sql(defaults.history),
                formatting_to_sql(defaults.formatting),
                retention_to_sql(defaults.keep_files),
                retention_to_sql(defaults.keep_messages),
                defaults.bitrate.kbps()
            ],
        )?;
        save_lists(&transaction, None, defaults.allowed.iter())?;
        transaction.commit()?;
        self.touch_rights()
    }
}

#[cfg(test)]
mod tests;
