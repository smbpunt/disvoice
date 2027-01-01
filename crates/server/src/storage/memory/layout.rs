//! Writing of the layout in memory.

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, Id, Position};

use super::MemoryStore;
use crate::channel_settings::{DefaultSettings, OwnSettings};
use crate::layout::{CategoryWriter, ChannelDraft, ChannelWriter, DefaultsWriter};
use crate::server_info::{StoredCategory, StoredChannel};
use crate::storage::StoreError;

/// Identifier following the largest already assigned (never reused).
pub(super) fn next_id<M>(existing: impl Iterator<Item = Id<M>>) -> Result<Id<M>, StoreError> {
    let max = existing.map(Id::get).max().unwrap_or(0);
    Id::new(max + 1).map_err(|error| StoreError::Corrupt(error.to_string()))
}

impl MemoryStore {
    /// Puts categories and channels back in display order, like SQLite.
    fn sort_layout(&mut self) {
        self.layout
            .categories
            .sort_by_key(|category| (category.position, category.id));
        let categories = self.layout.categories.clone();
        let rank = |id: Option<CategoryId>| {
            id.and_then(|id| categories.iter().position(|category| category.id == id))
        };
        self.layout
            .channels
            .sort_by_key(|channel| (rank(channel.category_id), channel.position, channel.id));
    }
}

impl CategoryWriter for MemoryStore {
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError> {
        let id = next_id(self.layout.categories.iter().map(|category| category.id))?;
        self.layout.categories.push(StoredCategory {
            id,
            name: name.clone(),
            position,
            own: OwnSettings::default(),
        });
        self.sort_layout();
        self.follow_rights()?;
        Ok(id)
    }

    fn save_categories(&mut self, categories: &[StoredCategory]) -> Result<(), StoreError> {
        for saved in categories {
            if let Some(category) = self.layout.categories.iter_mut().find(|c| c.id == saved.id) {
                *category = saved.clone();
            }
        }
        self.sort_layout();
        self.follow_rights()
    }

    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError> {
        self.layout.categories.retain(|category| category.id != id);
        for channel in &mut self.layout.channels {
            if channel.category_id == Some(id) {
                channel.category_id = None;
            }
        }
        self.sort_layout();
        self.follow_rights()
    }
}

impl DefaultsWriter for MemoryStore {
    fn save_defaults(&mut self, defaults: &DefaultSettings) -> Result<(), StoreError> {
        self.layout.defaults = defaults.clone();
        self.follow_rights()
    }
}

impl ChannelWriter for MemoryStore {
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError> {
        let id = next_id(self.layout.channels.iter().map(|channel| channel.id))?;
        self.layout.channels.push(StoredChannel {
            id,
            category_id: draft.category_id,
            name: draft.name.clone(),
            channel_type: draft.channel_type,
            position: draft.position,
            own: draft.own.clone(),
        });
        self.sort_layout();
        self.follow_rights()?;
        Ok(id)
    }

    fn save_channels(&mut self, channels: &[StoredChannel]) -> Result<(), StoreError> {
        for saved in channels {
            if let Some(channel) = self.layout.channels.iter_mut().find(|c| c.id == saved.id) {
                *channel = saved.clone();
            }
        }
        self.sort_layout();
        self.follow_rights()
    }

    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError> {
        self.layout.channels.retain(|channel| channel.id != id);
        self.messages.retain(|message| message.channel_id != id);
        self.forget_orphans();
        self.read_states.retain(|(_, channel), _| *channel != id);
        self.follow_rights()
    }
}
