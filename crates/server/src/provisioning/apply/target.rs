//! The layout that a configuration describes, ready to be written.

use disvoice_protocol::{CategoryId, RoleId, RoleName};

use super::{ApplyError, Created, rank};
use crate::channel_settings::RoleList;
use crate::config::{ChannelEntry, ConfigDocument, RoleNames};
use crate::rights::Roles;
use crate::server_info::{Layout, StoredCategory, StoredChannel};

/// What the target document does not say: the roles that its lists quote by
/// their names, and the identifiers assigned to the creations.
pub(super) struct Target<'a> {
    pub(super) roles: &'a Roles,
    pub(super) created: &'a Created,
}

impl Target<'_> {
    /// Layout described by `target`; positions are the ranks in the document.
    pub(super) fn layout(&self, target: &ConfigDocument) -> Result<Layout, ApplyError> {
        let defaults = target.defaults().with_lists(|names| self.list(names))?;
        let mut channels = self.channels(None, target.channels())?;
        let mut categories = Vec::new();
        for (index, category) in target.categories().iter().enumerate() {
            let position = rank(index);
            let created = || self.created.categories.get(&position).copied();
            let id = category.id.or_else(created).ok_or(ApplyError::MissingId)?;
            categories.push(StoredCategory {
                id,
                name: category.name.clone(),
                position,
                own: category.own.with_lists(|names| self.list(names))?,
            });
            channels.extend(self.channels(Some(id), &category.channels)?);
        }
        Ok(Layout {
            defaults,
            categories,
            channels,
        })
    }

    fn channels(
        &self,
        category_id: Option<CategoryId>,
        entries: &[ChannelEntry],
    ) -> Result<Vec<StoredChannel>, ApplyError> {
        let channel = |(index, entry): (usize, &ChannelEntry)| {
            let position = rank(index);
            let created = || {
                let place = (category_id, position);
                self.created.channels.get(&place).copied()
            };
            Ok(StoredChannel {
                id: entry.id.or_else(created).ok_or(ApplyError::MissingId)?,
                category_id,
                name: entry.name.clone(),
                channel_type: entry.settings.channel_type,
                position,
                own: entry.settings.own.with_lists(|names| self.list(names))?,
            })
        };
        entries.iter().enumerate().map(channel).collect()
    }

    /// Roles of these names, whatever their case.
    fn list(&self, names: &RoleNames) -> Result<RoleList, ApplyError> {
        let id = |name: &RoleName| -> Option<RoleId> {
            let mut roles = self.roles.list().iter();
            let role = roles.find(|role| role.name.key() == name.key())?;
            Some(role.id)
        };
        let ids: Option<Vec<RoleId>> = names.as_slice().iter().map(id).collect();
        RoleList::new(ids.ok_or(ApplyError::UnknownRole)?).map_err(|_| ApplyError::UnknownRole)
    }
}
