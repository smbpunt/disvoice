//! Categories and channels; their settings are in `channel_settings`.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, ChannelName, ChannelType, Position};
use rusqlite::{Connection, params};

use super::channel_settings::{Lists, OwnColumns, own_columns};
use super::{SqliteStore, decode, id_from_sql};
use crate::bootstrap::{InitialLayout, NewChannel};
use crate::rights::Channels;
use crate::roles::RolesReader;
use crate::server_info::{Layout, LayoutStore, StoredCategory, StoredChannel};
use crate::storage::StoreError;

fn position_to_sql(index: usize) -> Result<i64, StoreError> {
    decode(i64::try_from(index))
}

fn position_from_sql(value: i64) -> Result<Position, StoreError> {
    decode(u32::try_from(value)).map(Position)
}

/// Columns `kind` and `bitrate_kbps` of a channel. The second has no use but
/// for the rule of the table, which ties it to the type: the bitrate that
/// applies is a setting (migration 0030).
pub(super) fn type_to_sql(channel: ChannelType) -> (&'static str, Option<u32>) {
    match channel {
        ChannelType::Voice => ("voice", Some(64)),
        ChannelType::Text => ("text", None),
    }
}

fn type_from_sql(text: &str) -> Result<ChannelType, StoreError> {
    match text {
        "voice" => Ok(ChannelType::Voice),
        "text" => Ok(ChannelType::Text),
        other => Err(StoreError::Corrupt(format!(
            "unknown type of channel: {other}"
        ))),
    }
}

/// Row read from `channels`: identifier, category, name, type, position, then
/// its settings.
type ChannelRow = (i64, Option<i64>, String, String, i64, OwnColumns);

fn insert_channels(
    connection: &Connection,
    category: Option<i64>,
    channels: &[NewChannel],
) -> Result<(), StoreError> {
    for (index, channel) in channels.iter().enumerate() {
        let (kind, bitrate) = type_to_sql(channel.channel_type);
        connection.execute(
            "INSERT INTO channels (category_id, name, kind, bitrate_kbps, position)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                category,
                channel.name.as_str(),
                kind,
                bitrate,
                position_to_sql(index)?
            ],
        )?;
    }
    Ok(())
}

/// Writes the initial layout (in the caller's transaction).
pub(super) fn insert_layout(
    connection: &Connection,
    layout: &InitialLayout,
) -> Result<(), StoreError> {
    insert_channels(connection, None, &layout.channels)?;
    for (index, category) in layout.categories.iter().enumerate() {
        connection.execute(
            "INSERT INTO categories (name, position) VALUES (?1, ?2)",
            params![category.name.as_str(), position_to_sql(index)?],
        )?;
        let id = connection.last_insert_rowid();
        insert_channels(connection, Some(id), &category.channels)?;
    }
    Ok(())
}

impl SqliteStore {
    /// The channels are read again by the next who needs them.
    pub(super) fn forget_channels(&self) {
        self.channels.replace(None);
    }

    fn read_layout(&self) -> Result<Layout, StoreError> {
        let mut lists = self.permission_lists()?;
        Ok(Layout {
            categories: self.read_categories(&mut lists.categories)?,
            channels: self.read_channels(&mut lists.channels)?,
            defaults: self.default_settings(lists.server)?,
        })
    }

    fn read_categories(
        &self,
        lists: &mut HashMap<CategoryId, Lists>,
    ) -> Result<Vec<StoredCategory>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, name, position, history, formatting, keep_files, keep_messages,
                    own_bitrate_kbps
             FROM categories ORDER BY position, id",
        )?;
        let rows = statement.query_map([], |row| {
            let category: (i64, String, i64) = (row.get(0)?, row.get(1)?, row.get(2)?);
            Ok((category, own_columns(row, 3)?))
        })?;
        let categories = rows.map(|row| {
            let ((id, name, position), own) = row?;
            let id = id_from_sql(id)?;
            Ok(StoredCategory {
                id,
                name: decode(CategoryName::new(name))?,
                position: position_from_sql(position)?,
                own: own.with(lists.remove(&id))?,
            })
        });
        categories.collect()
    }

    fn read_channels(
        &self,
        lists: &mut HashMap<ChannelId, Lists>,
    ) -> Result<Vec<StoredChannel>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT c.id, c.category_id, c.name, c.kind, c.position, c.history,
                    c.formatting, c.keep_files, c.keep_messages, c.own_bitrate_kbps
             FROM channels c LEFT JOIN categories k ON k.id = c.category_id
             WHERE c.place = 'layout'
             ORDER BY k.position IS NOT NULL, k.position, k.id, c.position, c.id",
        )?;
        let rows = statement.query_map([], |row| {
            let row: ChannelRow = (
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                own_columns(row, 5)?,
            );
            Ok(row)
        })?;
        let channels = rows.map(|row| {
            let (id, category, name, kind, position, own) = row?;
            let id = id_from_sql(id)?;
            Ok(StoredChannel {
                id,
                category_id: category.map(id_from_sql).transpose()?,
                name: decode(ChannelName::new(name))?,
                channel_type: type_from_sql(&kind)?,
                position: position_from_sql(position)?,
                own: own.with(lists.remove(&id))?,
            })
        });
        channels.collect()
    }
}

impl LayoutStore for SqliteStore {
    fn layout(&self) -> Result<Layout, StoreError> {
        Ok(self.channels_now()?.layout().clone())
    }

    fn channels_now(&self) -> Result<Arc<Channels>, StoreError> {
        if let Some(channels) = self.channels.borrow().as_ref() {
            return Ok(Arc::clone(channels));
        }
        let roles = self.roles_now()?;
        let channels = Arc::new(Channels::new(self.read_layout()?, &roles));
        self.channels.replace(Some(Arc::clone(&channels)));
        Ok(channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::NewCategory;

    fn channel(name: &str, channel_type: ChannelType) -> NewChannel {
        NewChannel {
            name: ChannelName::new(name).unwrap(),
            channel_type,
        }
    }

    #[test]
    fn layout_round_trips_in_order() {
        let store = SqliteStore::open_in_memory().unwrap();
        let voice = ChannelType::Voice;
        let layout = InitialLayout {
            channels: vec![channel("accueil", ChannelType::Text)],
            categories: vec![
                NewCategory {
                    name: CategoryName::new("A").unwrap(),
                    channels: vec![channel("a1", voice), channel("a2", ChannelType::Text)],
                },
                NewCategory {
                    name: CategoryName::new("B").unwrap(),
                    channels: vec![channel("b1", ChannelType::Text)],
                },
            ],
        };
        insert_layout(&store.connection, &layout).unwrap();
        // Written behind the back of the store.
        store.forget_channels();
        let read = store.layout().unwrap();
        let names: Vec<&str> = read.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        let channels: Vec<&str> = read.channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(channels, ["accueil", "a1", "a2", "b1"]);
        assert_eq!(read.channels[0].category_id, None);
        assert_eq!(read.channels[1].category_id, Some(read.categories[0].id));
        assert_eq!(read.channels[1].channel_type, voice);
        assert_eq!(read.channels[2].position, Position(1));
    }
}
