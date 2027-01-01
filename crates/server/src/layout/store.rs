//! Writing of the layout: storage traits and execution of a plan.

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, ChannelName, ChannelType, Position};

use super::plan::{LayoutEdit, LayoutError, Step, plan};
use crate::agreement::Unconfirmed;
use crate::channel_settings::{DefaultSettings, OwnSettings};
use crate::provisioning::Atomic;
use crate::server_info::{Layout, LayoutStore, StoredCategory, StoredChannel};
use crate::storage::StoreError;

/// Writing of categories.
pub(crate) trait CategoryWriter {
    /// Creates a category, which follows every setting of the server.
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError>;
    /// Stores name, position and settings of these categories, in one go.
    fn save_categories(&mut self, categories: &[StoredCategory]) -> Result<(), StoreError>;
    /// Deletes a category.
    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError>;
}

/// Channel to insert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelDraft {
    /// Parent category.
    pub(crate) category_id: Option<CategoryId>,
    /// Name.
    pub(crate) name: ChannelName,
    /// Voice or text.
    pub(crate) channel_type: ChannelType,
    /// Position in the category.
    pub(crate) position: Position,
    /// Its settings.
    pub(crate) own: OwnSettings,
}

/// Writing of channels.
pub(crate) trait ChannelWriter {
    /// Creates a channel.
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError>;
    /// Stores these channels (name, category, position, settings), in one go.
    fn save_channels(&mut self, channels: &[StoredChannel]) -> Result<(), StoreError>;
    /// Deletes a channel, its history and its unread counts.
    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError>;
}

/// Writing of the settings of the server.
pub(crate) trait DefaultsWriter {
    /// Stores the settings that everything follows.
    fn save_defaults(&mut self, defaults: &DefaultSettings) -> Result<(), StoreError>;
}

/// Failure of a layout change.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EditError {
    /// Refused by the rules.
    #[error(transparent)]
    Refused(#[from] LayoutError),
    /// It does what nobody agreed to (F609, F614).
    #[error(transparent)]
    Unconfirmed(#[from] Unconfirmed),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Layout before and after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Applied {
    /// Layout before.
    pub(crate) before: Layout,
    /// Layout after.
    pub(crate) after: Layout,
}

/// Applies `edit` in one transaction, entirely or not at all, and returns the
/// layout before and after; `accepts` may still refuse what it gives. To be run
/// on the database thread.
pub(crate) fn apply<S>(
    store: &mut S,
    edit: LayoutEdit,
    accepts: impl FnOnce(&Applied) -> Result<(), EditError>,
) -> Result<Applied, EditError>
where
    S: LayoutStore + CategoryWriter + ChannelWriter + DefaultsWriter + Atomic,
{
    store.atomically(|store| {
        let before = store.layout()?;
        let steps = plan(&before, edit)?;
        for step in steps {
            execute(store, step)?;
        }
        let after = store.layout()?;
        let applied = Applied { before, after };
        accepts(&applied)?;
        Ok(applied)
    })
}

fn execute<S: CategoryWriter + ChannelWriter + DefaultsWriter>(
    store: &mut S,
    step: Step,
) -> Result<(), StoreError> {
    match step {
        Step::InsertCategory { name, position } => {
            store.insert_category(&name, position).map(|_| ())
        }
        Step::InsertChannel {
            category_id,
            name,
            channel_type,
            position,
        } => {
            let draft = ChannelDraft {
                category_id,
                name,
                channel_type,
                position,
                own: OwnSettings::default(),
            };
            store.insert_channel(&draft).map(|_| ())
        }
        Step::SaveCategories(categories) => store.save_categories(&categories),
        Step::SaveChannels(channels) => store.save_channels(&channels),
        Step::SaveDefaults(defaults) => store.save_defaults(&defaults),
        Step::DeleteCategory(id) => store.delete_category(id),
        Step::DeleteChannel(id) => store.delete_channel(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory::MemoryStore;

    fn any(_: &Applied) -> Result<(), EditError> {
        Ok(())
    }

    fn names(layout: &Layout) -> Vec<(Option<u64>, String, u32)> {
        layout
            .channels
            .iter()
            .map(|c| {
                let category = c.category_id.map(CategoryId::get);
                (category, c.name.as_str().to_owned(), c.position.0)
            })
            .collect()
    }

    #[test]
    fn edits_are_applied_through_the_store() {
        let mut store = MemoryStore::default();
        let create = LayoutEdit::CreateCategory {
            name: CategoryName::new("Jeux").unwrap(),
        };
        let layout = apply(&mut store, create, any).unwrap().after;
        let category = layout.categories[0].id;
        for name in ["a", "b"] {
            let edit = LayoutEdit::CreateChannel {
                category_id: Some(category),
                name: ChannelName::new(name).unwrap(),
                channel_type: ChannelType::Voice,
            };
            apply(&mut store, edit, any).unwrap();
        }
        let delete = LayoutEdit::DeleteCategory {
            category_id: category,
        };
        let layout = apply(&mut store, delete, any).unwrap().after;
        assert!(layout.categories.is_empty());
        assert_eq!(
            names(&layout),
            [(None, "a".into(), 0), (None, "b".into(), 1)]
        );
        let edit = LayoutEdit::DeleteCategory {
            category_id: category,
        };
        assert!(matches!(
            apply(&mut store, edit, any),
            Err(EditError::Refused(LayoutError::NotFound))
        ));
    }
}
