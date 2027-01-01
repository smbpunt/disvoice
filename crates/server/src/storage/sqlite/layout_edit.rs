//! Writing of categories and channels.

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, Position};
use rusqlite::params;

use super::channel_settings::{Owner, save_own};
use super::layout::type_to_sql;
use super::{SqliteStore, id_from_sql, id_to_sql};
use crate::layout::{CategoryWriter, ChannelDraft, ChannelWriter};
use crate::server_info::{StoredCategory, StoredChannel};
use crate::storage::StoreError;

fn position_to_sql(position: Position) -> i64 {
    i64::from(position.0)
}

impl CategoryWriter for SqliteStore {
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError> {
        self.connection.execute(
            "INSERT INTO categories (name, position) VALUES (?1, ?2)",
            params![name.as_str(), position_to_sql(position)],
        )?;
        self.touch_rights();
        id_from_sql(self.connection.last_insert_rowid())
    }

    fn save_categories(&mut self, categories: &[StoredCategory]) -> Result<(), StoreError> {
        // Savepoint: alone, a transaction; within that of
        // the caller (application of a configuration), it nests in it.
        let transaction = self.connection.savepoint()?;
        for category in categories {
            let id = id_to_sql(category.id)?;
            transaction.execute(
                "UPDATE categories SET name = ?2, position = ?3 WHERE id = ?1",
                params![
                    id,
                    category.name.as_str(),
                    position_to_sql(category.position)
                ],
            )?;
            save_own(&transaction, Owner::Category(id), &category.own)?;
        }
        transaction.commit()?;
        self.touch_rights();
        Ok(())
    }

    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError> {
        // Its lists leave with it (ON DELETE CASCADE).
        self.connection
            .execute("DELETE FROM categories WHERE id = ?1", [id_to_sql(id)?])?;
        self.touch_rights();
        Ok(())
    }
}

impl ChannelWriter for SqliteStore {
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError> {
        let (kind, bitrate) = type_to_sql(draft.channel_type);
        let category = draft.category_id.map(id_to_sql).transpose()?;
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "INSERT INTO channels (category_id, name, kind, bitrate_kbps, position)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                category,
                draft.name.as_str(),
                kind,
                bitrate,
                position_to_sql(draft.position)
            ],
        )?;
        let id = transaction.last_insert_rowid();
        save_own(&transaction, Owner::Channel(id), &draft.own)?;
        transaction.commit()?;
        self.touch_rights();
        id_from_sql(id)
    }

    fn save_channels(&mut self, channels: &[StoredChannel]) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        for channel in channels {
            let id = id_to_sql(channel.id)?;
            let category = channel.category_id.map(id_to_sql).transpose()?;
            transaction.execute(
                "UPDATE channels SET category_id = ?2, name = ?3, position = ?4 WHERE id = ?1",
                params![
                    id,
                    category,
                    channel.name.as_str(),
                    position_to_sql(channel.position)
                ],
            )?;
            save_own(&transaction, Owner::Channel(id), &channel.own)?;
        }
        transaction.commit()?;
        self.touch_rights();
        Ok(())
    }

    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError> {
        // Messages, unread counts and lists of roles leave with the channel,
        // reactions and pins with their messages (ON DELETE CASCADE).
        self.connection
            .execute("DELETE FROM channels WHERE id = ?1", [id_to_sql(id)?])?;
        self.touch_rights();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel_settings::fixtures::every_own;
    use crate::server_info::LayoutStore;
    use disvoice_protocol::{ChannelName, ChannelType};

    #[test]
    fn categories_and_channels_are_written_and_deleted() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let category = store
            .insert_category(&CategoryName::new("Jeux").unwrap(), Position(0))
            .unwrap();
        let draft = ChannelDraft {
            category_id: Some(category),
            name: ChannelName::new("vocal").unwrap(),
            channel_type: ChannelType::Voice,
            position: Position(0),
            own: every_own(&[4]),
        };
        let channel = store.insert_channel(&draft).unwrap();
        let mut info = store.layout().unwrap().channels[0].clone();
        assert_eq!(info.channel_type, draft.channel_type);
        assert_eq!(info.id, channel);
        assert_eq!(info.own, draft.own);
        info.category_id = None;
        info.own = every_own(&[]);
        store.save_channels(&[info.clone()]).unwrap();
        assert_eq!(store.layout().unwrap().channels, [info]);
        store.delete_category(category).unwrap();
        store.delete_channel(channel).unwrap();
        let layout = store.layout().unwrap();
        assert!(layout.channels.is_empty() && layout.categories.is_empty());
    }
}
