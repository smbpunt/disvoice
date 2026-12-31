//! Writing of categories and channels.

use disvoice_protocol::{CategoryId, CategoryInfo, CategoryName, ChannelId, ChannelInfo, Position};
use rusqlite::params;

use super::files::files_to_sql;
use super::layout::{
    audience_to_sql, formatting_to_sql, history_to_sql, kind_to_sql, retention_to_sql,
};
use super::{RightsTouch, SqliteStore, id_from_sql, id_to_sql};
use crate::layout::{CategoryWriter, ChannelDraft, ChannelWriter};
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
        self.rights = RightsTouch::Touched;
        id_from_sql(self.connection.last_insert_rowid())
    }

    fn save_categories(&mut self, categories: &[CategoryInfo]) -> Result<(), StoreError> {
        // Savepoint: alone, a transaction; within that of
        // the caller (application of a configuration), it nests in it.
        let transaction = self.connection.savepoint()?;
        for category in categories {
            transaction.execute(
                "UPDATE categories SET name = ?2, position = ?3 WHERE id = ?1",
                params![
                    id_to_sql(category.id)?,
                    category.name.as_str(),
                    position_to_sql(category.position)
                ],
            )?;
        }
        transaction.commit()?;
        self.rights = RightsTouch::Touched;
        Ok(())
    }

    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError> {
        self.connection
            .execute("DELETE FROM categories WHERE id = ?1", [id_to_sql(id)?])?;
        self.rights = RightsTouch::Touched;
        Ok(())
    }
}

impl ChannelWriter for SqliteStore {
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError> {
        let columns = kind_to_sql(draft.kind);
        let category = draft.category_id.map(id_to_sql).transpose()?;
        self.connection.execute(
            "INSERT INTO channels (category_id, name, kind, bitrate_kbps, position, history,
                                   audience, share, formatting, files, keep_files,
                                   keep_messages, webcam, playback)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                category,
                draft.name.as_str(),
                columns.kind,
                columns.bitrate,
                position_to_sql(draft.position),
                history_to_sql(draft.history),
                audience_to_sql(draft.audience),
                columns.share,
                formatting_to_sql(draft.formatting),
                files_to_sql(draft.files),
                retention_to_sql(draft.keep_files),
                retention_to_sql(draft.keep_messages),
                columns.webcam,
                columns.playback
            ],
        )?;
        self.rights = RightsTouch::Touched;
        id_from_sql(self.connection.last_insert_rowid())
    }

    fn save_channels(&mut self, channels: &[ChannelInfo]) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        for channel in channels {
            let columns = kind_to_sql(channel.kind);
            let category = channel.category_id.map(id_to_sql).transpose()?;
            transaction.execute(
                "UPDATE channels SET category_id = ?2, name = ?3, kind = ?4,
                 bitrate_kbps = ?5, position = ?6, history = ?7, audience = ?8, share = ?9,
                 formatting = ?10, files = ?11, keep_files = ?12, keep_messages = ?13,
                 webcam = ?14, playback = ?15
                 WHERE id = ?1",
                params![
                    id_to_sql(channel.id)?,
                    category,
                    channel.name.as_str(),
                    columns.kind,
                    columns.bitrate,
                    position_to_sql(channel.position),
                    history_to_sql(channel.history),
                    audience_to_sql(channel.audience),
                    columns.share,
                    formatting_to_sql(channel.formatting),
                    files_to_sql(channel.files),
                    retention_to_sql(channel.keep_files),
                    retention_to_sql(channel.keep_messages),
                    columns.webcam,
                    columns.playback
                ],
            )?;
        }
        transaction.commit()?;
        self.rights = RightsTouch::Touched;
        Ok(())
    }

    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError> {
        // Messages and unread counts leave with the channel, reactions and pins
        // with their messages (ON DELETE CASCADE).
        self.connection
            .execute("DELETE FROM channels WHERE id = ?1", [id_to_sql(id)?])?;
        self.rights = RightsTouch::Touched;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_info::LayoutStore;
    use disvoice_protocol::{Bitrate, ChannelAudience, ChannelKind, ChannelName, HistoryMode};

    #[test]
    fn categories_and_channels_are_written_and_deleted() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let category = store
            .insert_category(&CategoryName::new("Jeux").unwrap(), Position(0))
            .unwrap();
        let draft = ChannelDraft {
            category_id: Some(category),
            name: ChannelName::new("vocal").unwrap(),
            kind: ChannelKind::Voice {
                playback: disvoice_protocol::PlaybackPolicy::Nobody,
                bitrate: Bitrate::DEFAULT,
                share: disvoice_protocol::SharePolicy::Everyone,
                webcam: disvoice_protocol::SharePolicy::Nobody,
            },
            position: Position(0),
            history: HistoryMode::default(),
            audience: ChannelAudience::default(),
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::Days7,
            keep_messages: disvoice_protocol::Retention::Forever,
        };
        let channel = store.insert_channel(&draft).unwrap();
        let mut info = store.layout().unwrap().channels[0].clone();
        assert_eq!(info.kind, draft.kind);
        assert_eq!(info.id, channel);
        assert_eq!(info.keep_files, disvoice_protocol::Retention::Days7);
        info.kind = ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::Admins,
            bitrate: Bitrate::from_kbps(128).unwrap(),
            share: disvoice_protocol::SharePolicy::Admins,
            webcam: disvoice_protocol::SharePolicy::Everyone,
        };
        info.category_id = None;
        info.history = HistoryMode::Full;
        info.audience = ChannelAudience::Admins;
        info.keep_messages = disvoice_protocol::Retention::Days365;
        store.save_channels(&[info.clone()]).unwrap();
        assert_eq!(store.layout().unwrap().channels, [info]);
        store.delete_category(category).unwrap();
        store.delete_channel(channel).unwrap();
        assert_eq!(
            store.layout().unwrap(),
            crate::server_info::Layout::default()
        );
    }
}
