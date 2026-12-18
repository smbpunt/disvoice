//! Rights on the profiles (F278, F283, F293 to F296, F302, F303, F312):
//! everyone changes their own, an admin also changes the nickname of another
//! and removes the tagline, a link or the picture of anyone. Reading a
//! profile is open to every session (F277); a part disabled by the server
//! reads empty, except for an admin, and no picture is served.

use disvoice_protocol::{
    ErrorCode, FeatureState, ProfileFeatures, ProfileLinks, Role, Tagline, UserId,
};

use super::{Action, Denied, Ownership, authorize};

/// Authorizes `caller`, of role `role`, to change the profile of `target`:
/// their own always, another's for an admin only (F283).
pub(crate) fn authorize_profile_change(
    role: Role,
    caller: UserId,
    target: UserId,
) -> Result<(), Denied> {
    authorize(role, Action::EditProfile(Ownership::of(caller, target)))
}

/// Authorizes `clear_tagline` and `remove_link`: admins only, whoever the
/// target, the admin included; a member is refused even on themselves, they
/// have `set_tagline` and `set_links` (F296).
pub(crate) fn authorize_profile_moderation(role: Role) -> Result<(), Denied> {
    authorize(role, Action::ModerateProfile)
}

/// The part of the profile is disabled by the server (F312).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("profile part disabled")]
pub(crate) struct PartDisabled;

impl From<PartDisabled> for ErrorCode {
    fn from(_: PartDisabled) -> Self {
        ErrorCode::ProfilePartDisabled
    }
}

/// A member changes a part of their own profile only if the server enables
/// it (F312, P6), admins included; removals by an admin do not go through
/// here.
pub(crate) fn require_part(state: FeatureState) -> Result<(), PartDisabled> {
    match state {
        FeatureState::Enabled => Ok(()),
        FeatureState::Disabled => Err(PartDisabled),
    }
}

/// Refusal of a change of a profile: the role, or the part disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ProfileRefusal {
    /// The role does not allow it.
    #[error(transparent)]
    Denied(#[from] Denied),
    /// The part is disabled by the server (F312).
    #[error(transparent)]
    PartDisabled(#[from] PartDisabled),
}

impl From<ProfileRefusal> for ErrorCode {
    fn from(refusal: ProfileRefusal) -> Self {
        match refusal {
            ProfileRefusal::Denied(denied) => denied.into(),
            ProfileRefusal::PartDisabled(disabled) => disabled.into(),
        }
    }
}

/// Authorizes `caller`, of role `role`, to remove the picture of `target`
/// (F302): their own while pictures are enabled (`photos`, F312), admins
/// included; another's for an admin only, whatever the parts enabled.
pub(crate) fn authorize_avatar_removal(
    role: Role,
    caller: UserId,
    target: UserId,
    photos: FeatureState,
) -> Result<(), ProfileRefusal> {
    match Ownership::of(caller, target) {
        Ownership::Own => {
            authorize(role, Action::EditProfile(Ownership::Own))?;
            Ok(require_part(photos)?)
        }
        Ownership::Others => Ok(authorize(role, Action::ModerateProfile)?),
    }
}

/// May a session download a profile picture (F303, F312)? Every
/// connected session reads every picture while pictures are enabled; none
/// while they are disabled, admins included. The token was checked before.
pub(crate) fn can_read_avatars(photos: FeatureState) -> bool {
    match photos {
        FeatureState::Enabled => true,
        FeatureState::Disabled => false,
    }
}

/// Tagline and links of a profile as a reader of role `role` sees them: a
/// disabled part reads empty, except for an admin, who still reads it to be
/// able to remove it (F312, P6).
pub(crate) fn parts_for(
    role: Role,
    features: ProfileFeatures,
    tagline: Option<Tagline>,
    links: ProfileLinks,
) -> (Option<Tagline>, ProfileLinks) {
    let reads = |state| match (role, state) {
        (Role::Admin, _) | (Role::Member, FeatureState::Enabled) => true,
        (Role::Member, FeatureState::Disabled) => false,
    };
    let tagline = tagline.filter(|_| reads(features.taglines));
    let links = if reads(features.links) {
        links
    } else {
        ProfileLinks::default()
    };
    (tagline, links)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{LinkHandle, LinkSite, ProfileLink};

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn everyone_changes_their_own_profile() {
        for role in [Role::Member, Role::Admin] {
            assert!(authorize_profile_change(role, user(1), user(1)).is_ok());
        }
    }

    #[test]
    fn only_admins_change_the_profile_of_another() {
        assert!(authorize_profile_change(Role::Admin, user(1), user(2)).is_ok());
        let denied = authorize_profile_change(Role::Member, user(1), user(2)).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }

    #[test]
    fn only_admins_remove_a_tagline_or_a_link() {
        assert!(authorize_profile_moderation(Role::Admin).is_ok());
        let denied = authorize_profile_moderation(Role::Member).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }

    #[test]
    fn a_disabled_part_cannot_be_changed() {
        assert_eq!(require_part(FeatureState::Enabled), Ok(()));
        let refused = require_part(FeatureState::Disabled).unwrap_err();
        assert_eq!(ErrorCode::from(refused), ErrorCode::ProfilePartDisabled);
    }

    /// F302, F312: one's own picture while pictures are enabled, admins
    /// included; another's for an admin only, enabled or not.
    #[test]
    fn a_picture_is_removed_by_its_owner_or_an_admin() {
        let (on, off) = (FeatureState::Enabled, FeatureState::Disabled);
        for role in [Role::Member, Role::Admin] {
            assert_eq!(authorize_avatar_removal(role, user(1), user(1), on), Ok(()));
            let refused = authorize_avatar_removal(role, user(1), user(1), off).unwrap_err();
            assert_eq!(ErrorCode::from(refused), ErrorCode::ProfilePartDisabled);
        }
        for photos in [on, off] {
            let admin = authorize_avatar_removal(Role::Admin, user(1), user(2), photos);
            assert_eq!(admin, Ok(()));
            let member = authorize_avatar_removal(Role::Member, user(1), user(2), photos);
            assert_eq!(ErrorCode::from(member.unwrap_err()), ErrorCode::Forbidden);
        }
    }

    #[test]
    fn no_picture_is_read_while_pictures_are_disabled() {
        assert!(can_read_avatars(FeatureState::Enabled));
        assert!(!can_read_avatars(FeatureState::Disabled));
    }

    #[test]
    fn a_disabled_part_reads_empty_except_for_an_admin() {
        let tagline = Some(Tagline::new("Salut").unwrap());
        let link = ProfileLink {
            site: LinkSite::Github,
            handle: LinkHandle::new("alice").unwrap(),
        };
        let links = ProfileLinks::new(vec![link]).unwrap();
        let disabled = ProfileFeatures {
            photos: FeatureState::Enabled,
            links: FeatureState::Disabled,
            taglines: FeatureState::Disabled,
        };
        let full = (tagline.clone(), links.clone());
        let read = |role, features| parts_for(role, features, tagline.clone(), links.clone());
        assert_eq!(read(Role::Member, ProfileFeatures::default()), full);
        assert_eq!(read(Role::Admin, disabled), full);
        let empty = (None, ProfileLinks::default());
        assert_eq!(read(Role::Member, disabled), empty);
        let only_links = ProfileFeatures {
            links: FeatureState::Enabled,
            ..disabled
        };
        assert_eq!(read(Role::Member, only_links), (None, links.clone()));
    }
}
