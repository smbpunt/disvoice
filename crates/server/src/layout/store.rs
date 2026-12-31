//! Writing of the layout: storage traits and execution of a plan.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelInfo, ChannelKind, ChannelName, HistoryMode, Position,
};

use super::plan::{LayoutEdit, LayoutError, Step, plan};
use crate::provisioning::Atomic;
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

/// Writing of categories.
pub(crate) trait CategoryWriter {
    /// Creates a category.
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError>;
    /// Stores name and position of these categories, in one go.
    fn save_categories(&mut self, categories: &[CategoryInfo]) -> Result<(), StoreError>;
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
    /// Kind and bitrate.
    pub(crate) kind: ChannelKind,
    /// Position in the category.
    pub(crate) position: Position,
    /// Full history or since arrival.
    pub(crate) history: HistoryMode,
    /// Everyone, or reserved to admins.
    pub(crate) audience: ChannelAudience,
    /// Who sends files (F236).
    pub(crate) files: disvoice_protocol::FilePolicy,
    /// Formatted or raw text (F199).
    pub(crate) formatting: ChannelFormatting,
    /// How long its files are kept (F258).
    pub(crate) keep_files: disvoice_protocol::Retention,
    /// How long its messages are kept (F258).
    pub(crate) keep_messages: disvoice_protocol::Retention,
}

/// Writing of channels.
pub(crate) trait ChannelWriter {
    /// Creates a channel.
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError>;
    /// Stores these channels (name, kind, category, position, history,
    /// access, formatting, files, retention), in one go.
    fn save_channels(&mut self, channels: &[ChannelInfo]) -> Result<(), StoreError>;
    /// Deletes a channel, its history and its unread counts.
    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError>;
}

/// Failure of a layout change.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EditError {
    /// Refused by the rules.
    #[error(transparent)]
    Refused(#[from] LayoutError),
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
/// layout before and after. To be run on the database thread.
pub(crate) fn apply<S>(
    store: &mut S,
    edit: LayoutEdit,
    default_bitrate: Bitrate,
) -> Result<Applied, EditError>
where
    S: LayoutStore + CategoryWriter + ChannelWriter + Atomic,
{
    store.atomically(|store| {
        let before = store.layout()?;
        let steps = plan(&before, edit, default_bitrate)?;
        for step in steps {
            execute(store, step)?;
        }
        let after = store.layout()?;
        Ok(Applied { before, after })
    })
}

fn execute<S: CategoryWriter + ChannelWriter>(store: &mut S, step: Step) -> Result<(), StoreError> {
    match step {
        Step::InsertCategory { name, position } => {
            store.insert_category(&name, position).map(|_| ())
        }
        Step::InsertChannel {
            category_id,
            name,
            kind,
            position,
        } => {
            let draft = ChannelDraft {
                category_id,
                name,
                kind,
                position,
                history: HistoryMode::default(),
                audience: ChannelAudience::default(),
                formatting: ChannelFormatting::default(),
                files: disvoice_protocol::FilePolicy::default(),
                keep_files: disvoice_protocol::Retention::default(),
                keep_messages: disvoice_protocol::Retention::default(),
            };
            store.insert_channel(&draft).map(|_| ())
        }
        Step::SaveCategories(categories) => store.save_categories(&categories),
        Step::SaveChannels(channels) => store.save_channels(&channels),
        Step::DeleteCategory(id) => store.delete_category(id),
        Step::DeleteChannel(id) => store.delete_channel(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory::MemoryStore;
    use disvoice_protocol::ChannelType;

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
        let default = Bitrate::DEFAULT;
        let create = LayoutEdit::CreateCategory {
            name: CategoryName::new("Jeux").unwrap(),
        };
        let layout = apply(&mut store, create, default).unwrap().after;
        let category = layout.categories[0].id;
        for name in ["a", "b"] {
            let edit = LayoutEdit::CreateChannel {
                category_id: Some(category),
                name: ChannelName::new(name).unwrap(),
                channel_type: ChannelType::Voice,
            };
            apply(&mut store, edit, default).unwrap();
        }
        let delete = LayoutEdit::DeleteCategory {
            category_id: category,
        };
        let layout = apply(&mut store, delete, default).unwrap().after;
        assert!(layout.categories.is_empty());
        assert_eq!(
            names(&layout),
            [(None, "a".into(), 0), (None, "b".into(), 1)]
        );
        let edit = LayoutEdit::DeleteCategory {
            category_id: category,
        };
        assert!(matches!(
            apply(&mut store, edit, default),
            Err(EditError::Refused(LayoutError::NotFound))
        ));
    }
}
