//! Rights on the profiles (F278, F283, F293 to F296, F302, F303, F312):
//! everyone changes their own; that of another goes through
//! [`Roles::act_on`]. Reading a
//! profile is open to whoever knows the member (F277, F602); a part disabled by the server
//! reads empty, except for whoever manages the members, and no picture is served.

use disvoice_protocol::{
    ErrorCode, FeatureState, ProfileFeatures, ProfileLinks, ServerRight, Tagline, UserId,
};

use super::{Denied, Gesture, Met, Ownership, Powers, Roles};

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

/// Refusal of a change of a profile: the roles, or the part disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ProfileRefusal {
    /// The roles do not allow it.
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

/// Authorizes `by` to remove the picture of `target` (F302): their own while
/// pictures are enabled (`photos`, F312), admins included; another's by
/// managing the members, whatever the parts enabled.
pub(crate) fn authorize_avatar_removal(
    roles: &Roles,
    by: UserId,
    target: (UserId, Met),
    photos: FeatureState,
) -> Result<(), ProfileRefusal> {
    roles.act_on(by, target, Gesture::RemoveAvatar)?;
    match Ownership::of(by, target.0) {
        Ownership::Own => Ok(require_part(photos)?),
        Ownership::Others => Ok(()),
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

/// Tagline and links of a profile as a reader sees them: a disabled part reads
/// empty, except for whoever manages the members, who still reads it to be
/// able to remove it (F312, P6).
pub(crate) fn parts_for(
    powers: Powers,
    features: ProfileFeatures,
    tagline: Option<Tagline>,
    links: ProfileLinks,
) -> (Option<Tagline>, ProfileLinks) {
    let reads = |state| match state {
        FeatureState::Enabled => true,
        FeatureState::Disabled => powers.has(ServerRight::ManageMembers),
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
    use crate::rights::fixtures::{Rank, roles_of};

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn a_disabled_part_cannot_be_changed() {
        assert_eq!(require_part(FeatureState::Enabled), Ok(()));
        let refused = require_part(FeatureState::Disabled).unwrap_err();
        assert_eq!(ErrorCode::from(refused), ErrorCode::ProfilePartDisabled);
    }

    /// F302, F312: one's own picture while pictures are enabled, admins
    /// included; another's by managing the members, enabled or not.
    #[test]
    fn a_picture_is_removed_by_its_owner_or_a_moderator() {
        let roles = roles_of(&[
            (1, Rank::Member),
            (2, Rank::Admin),
            (3, Rank::With(ServerRight::ManageMembers)),
            (4, Rank::Member),
        ]);
        let remove = |by, target, photos| {
            let removed = authorize_avatar_removal(
                &roles,
                user(by),
                (user(target), Met::in_voice(true)),
                photos,
            );
            removed.map_err(ErrorCode::from)
        };
        let (on, off) = (FeatureState::Enabled, FeatureState::Disabled);
        for own in 1..=3 {
            assert_eq!(remove(own, own, on), Ok(()));
            assert_eq!(remove(own, own, off), Err(ErrorCode::ProfilePartDisabled));
        }
        for photos in [on, off] {
            assert_eq!(remove(2, 1, photos), Ok(()));
            assert_eq!(remove(3, 1, photos), Ok(()));
            assert_eq!(remove(3, 2, photos), Err(ErrorCode::Forbidden));
            assert_eq!(remove(4, 1, photos), Err(ErrorCode::Forbidden));
        }
    }

    #[test]
    fn no_picture_is_read_while_pictures_are_disabled() {
        assert!(can_read_avatars(FeatureState::Enabled));
        assert!(!can_read_avatars(FeatureState::Disabled));
    }

    #[test]
    fn a_disabled_part_reads_empty_except_for_a_moderator() {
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
        let read = |powers, features| parts_for(powers, features, tagline.clone(), links.clone());
        assert_eq!(read(Powers::member(), ProfileFeatures::default()), full);
        assert_eq!(read(Powers::admin(), disabled), full);
        let manager = Powers::with(ServerRight::ManageMembers);
        assert_eq!(read(manager, disabled), full);
        let empty = (None, ProfileLinks::default());
        assert_eq!(read(Powers::member(), disabled), empty);
        let only_links = ProfileFeatures {
            links: FeatureState::Enabled,
            ..disabled
        };
        assert_eq!(read(Powers::member(), only_links), (None, links.clone()));
    }
}
