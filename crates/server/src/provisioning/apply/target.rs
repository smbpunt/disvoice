//! The roles and the layout that a configuration describes, ready to be
//! written.

use disvoice_protocol::{CategoryId, RoleId, RoleName};

use super::{ApplyError, Created, rank};
use crate::channel_settings::RoleList;
use crate::config::{ChannelEntry, ConfigDocument, RoleEntry, RoleNames, recognized};
use crate::rights::Role;
use crate::server_info::{Layout, StoredCategory, StoredChannel};

/// Roles described by `target`, the highest first, `current` describing those
/// that there are; the others are `created`.
pub(in crate::provisioning) fn roles(
    (current, target): (&[RoleEntry], &ConfigDocument),
    created: &Created,
) -> Result<Vec<Role>, ApplyError> {
    let known = recognized(current, target.roles());
    let ids = known.into_iter().enumerate().map(|(index, known)| {
        let known = known.and_then(|rank| current.get(rank)?.id);
        let id = known.or_else(|| created.roles.get(&rank(index)).copied());
        id.ok_or(ApplyError::MissingId)
    });
    let ids = ids.collect::<Result<Vec<_>, ApplyError>>()?;
    let named = |name: &RoleName| {
        let mut roles = target.roles().iter().zip(&ids);
        let role = roles.find(|(role, _)| role.name.key() == name.key());
        role.map(|(_, id)| *id).ok_or(ApplyError::UnknownRole)
    };
    let roles = target.roles().iter().zip(&ids).map(|(role, id)| {
        Ok(Role {
            id: *id,
            name: role.name.clone(),
            color: role.settings.color,
            kind: role.kind,
            parent: role.settings.parent.as_ref().map(named).transpose()?,
            rights: role.settings.rights,
        })
    });
    roles.collect()
}

/// What the target document does not say: the identifiers of the roles that its
/// lists quote by their names, and those assigned to the creations.
pub(in crate::provisioning) struct Target<'a> {
    pub(in crate::provisioning) roles: &'a [Role],
    pub(in crate::provisioning) created: &'a Created,
}

impl Target<'_> {
    /// Layout described by `target`; positions are the ranks in the document.
    pub(in crate::provisioning) fn layout(
        &self,
        target: &ConfigDocument,
    ) -> Result<Layout, ApplyError> {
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
            let mut roles = self.roles.iter();
            let role = roles.find(|role| role.name.key() == name.key())?;
            Some(role.id)
        };
        let ids: Option<Vec<RoleId>> = names.as_slice().iter().map(id).collect();
        RoleList::new(ids.ok_or(ApplyError::UnknownRole)?).map_err(|_| ApplyError::UnknownRole)
    }
}
