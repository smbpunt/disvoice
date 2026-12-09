//! Écriture de la disposition : traits de stockage et exécution d'un plan.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelInfo, ChannelKind, ChannelName, HistoryMode, Position,
};

use super::plan::{LayoutEdit, LayoutError, Step, plan};
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

/// Écriture des catégories.
pub(crate) trait CategoryWriter {
    /// Crée une catégorie.
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError>;
    /// Enregistre nom et position de ces catégories, d'un seul tenant.
    fn save_categories(&mut self, categories: &[CategoryInfo]) -> Result<(), StoreError>;
    /// Supprime une catégorie.
    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError>;
}

/// Canal à insérer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelDraft {
    /// Catégorie parente.
    pub(crate) category_id: Option<CategoryId>,
    /// Nom.
    pub(crate) name: ChannelName,
    /// Nature et débit.
    pub(crate) kind: ChannelKind,
    /// Position dans la catégorie.
    pub(crate) position: Position,
    /// Historique complet ou depuis l'arrivée.
    pub(crate) history: HistoryMode,
    /// Tous, ou réservé aux admins.
    pub(crate) audience: ChannelAudience,
    /// Texte mis en forme ou brut (F199).
    pub(crate) formatting: ChannelFormatting,
}

/// Écriture des canaux.
pub(crate) trait ChannelWriter {
    /// Crée un canal.
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError>;
    /// Enregistre ces canaux (nom, nature, catégorie, position, historique,
    /// accès, mise en forme), d'un seul tenant.
    fn save_channels(&mut self, channels: &[ChannelInfo]) -> Result<(), StoreError>;
    /// Supprime un canal, son historique et ses non-lus.
    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError>;
}

/// Échec d'une modification de la disposition.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EditError {
    /// Refusée par les règles.
    #[error(transparent)]
    Refused(#[from] LayoutError),
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Disposition avant et après une modification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Applied {
    /// Disposition avant.
    pub(crate) before: Layout,
    /// Disposition après.
    pub(crate) after: Layout,
}

/// Applique `edit` et rend la disposition avant et après. À exécuter d'un
/// bloc dans le thread de la base.
pub(crate) fn apply<S>(
    store: &mut S,
    edit: LayoutEdit,
    default_bitrate: Bitrate,
) -> Result<Applied, EditError>
where
    S: LayoutStore + CategoryWriter + ChannelWriter,
{
    let before = store.layout()?;
    let steps = plan(&before, edit, default_bitrate)?;
    for step in steps {
        execute(store, step)?;
    }
    let after = store.layout()?;
    Ok(Applied { before, after })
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
