//! Tagline and links of a profile (F293 to F296) and the parts enabled by
//! the server (F312), on the storage: to be run in one go on the database
//! thread. The traits are defined here, on the consumer side. A link is a
//! site of the list and a handle, never an address (L3).

use disvoice_protocol::{ProfileFeatures, ProfileLink, ProfileLinks, Tagline, UserId};

use super::store::ProfileError;
use crate::moderation::UserDirectory;
use crate::rights::require_part;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Reading of the tagline and the links of a member.
pub(crate) trait ProfilePartsReader {
    /// Tagline of this user; `None`: none.
    fn tagline(&self, user: UserId) -> Result<Option<Tagline>, StoreError>;
    /// Links of this user, in the order they chose.
    fn links(&self, user: UserId) -> Result<ProfileLinks, StoreError>;
}

/// Writing of the tagline and the links of a member.
pub(crate) trait ProfilePartsWriter {
    /// Gives this user this tagline; `None` removes it.
    fn write_tagline(&mut self, user: UserId, tagline: Option<&Tagline>) -> Result<(), StoreError>;
    /// Replaces the links of this user, in this order.
    fn write_links(&mut self, user: UserId, links: &ProfileLinks) -> Result<(), StoreError>;
}

/// Writing of the parts of the profile enabled by the server, section
/// `[profile]` of the file (F312).
pub(crate) trait ProfileFeaturesWriter {
    /// Stores the parts enabled.
    fn set_profile_features(&mut self, features: ProfileFeatures) -> Result<(), StoreError>;
}

/// Did a write change the profile?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Same value as before: nothing to tell.
    Unchanged,
    /// The profile changed: `profile_changed` goes to every session.
    Changed,
}

/// Tagline and links of a member as stored, with the parts enabled, before
/// filtering according to who reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredParts {
    /// Parts enabled by the server.
    pub(crate) features: ProfileFeatures,
    /// Tagline.
    pub(crate) tagline: Option<Tagline>,
    /// Links.
    pub(crate) links: ProfileLinks,
}

/// Tagline and links of `user`, with the parts enabled (F307, F312).
pub(crate) fn read_parts<S>(store: &S, user: UserId) -> Result<StoredParts, StoreError>
where
    S: SettingsStore + ProfilePartsReader,
{
    Ok(StoredParts {
        features: store.server_settings()?.profile_features,
        tagline: store.tagline(user)?,
        links: store.links(user)?,
    })
}

/// `set_tagline` of `user` on their own profile (F293): refused when
/// taglines are disabled (F312).
pub(crate) fn change_tagline<S>(
    store: &mut S,
    user: UserId,
    tagline: Option<Tagline>,
) -> Result<Outcome, ProfileError>
where
    S: SettingsStore + ProfilePartsReader + ProfilePartsWriter,
{
    require_part(store.server_settings()?.profile_features.taglines)?;
    if store.tagline(user)? == tagline {
        return Ok(Outcome::Unchanged);
    }
    store.write_tagline(user, tagline.as_ref())?;
    Ok(Outcome::Changed)
}

/// `set_links` of `user` on their own profile (F294): the whole list,
/// in its order; refused when links are disabled (F312).
pub(crate) fn change_links<S>(
    store: &mut S,
    user: UserId,
    links: &ProfileLinks,
) -> Result<Outcome, ProfileError>
where
    S: SettingsStore + ProfilePartsReader + ProfilePartsWriter,
{
    require_part(store.server_settings()?.profile_features.links)?;
    if store.links(user)? == *links {
        return Ok(Outcome::Unchanged);
    }
    store.write_links(user, links)?;
    Ok(Outcome::Changed)
}

/// `clear_tagline` of `target` by an admin, the right already checked
/// (F296): allowed whatever the parts enabled. Unknown user: `not_found`;
/// no tagline: nothing changes.
pub(crate) fn clear_tagline<S>(store: &mut S, target: UserId) -> Result<Outcome, ProfileError>
where
    S: UserDirectory + ProfilePartsReader + ProfilePartsWriter,
{
    store.user_by_id(target)?.ok_or(ProfileError::NotFound)?;
    if store.tagline(target)?.is_none() {
        return Ok(Outcome::Unchanged);
    }
    store.write_tagline(target, None)?;
    Ok(Outcome::Changed)
}

/// `remove_link` of `target` by an admin, the right already checked
/// (F296): allowed whatever the parts enabled. Unknown user or link absent
/// (same site and handle, case ignored, as for duplicates): `not_found`.
pub(crate) fn remove_link<S>(
    store: &mut S,
    target: UserId,
    link: &ProfileLink,
) -> Result<(), ProfileError>
where
    S: UserDirectory + ProfilePartsReader + ProfilePartsWriter,
{
    store.user_by_id(target)?.ok_or(ProfileError::NotFound)?;
    let mut kept: Vec<ProfileLink> = store.links(target)?.into();
    let position = kept
        .iter()
        .position(|known| known.same_as(link))
        .ok_or(ProfileError::NotFound)?;
    kept.remove(position);
    let kept = ProfileLinks::new(kept).map_err(|error| StoreError::Corrupt(error.to_string()))?;
    store.write_links(target, &kept)?;
    Ok(())
}

#[cfg(test)]
mod tests;
