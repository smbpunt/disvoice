//! Rights on the GIF library (F249, F251, F252): whose GIFs enter it, and
//! who manages it. Reading it is open to every session; sending one of its
//! GIFs is sending a file (`files`).

use disvoice_protocol::{ChannelAudience, Role};

use super::{Action, ChannelPolicy, Denied, authorize};

/// Do the GIFs sent in a channel set by `policy` feed the library, and
/// count as sends of its GIFs (F249, F250)? Only in a channel open to all
/// the members, whatever its history.
pub(crate) fn feeds_gif_library(policy: ChannelPolicy) -> bool {
    match policy.audience {
        ChannelAudience::Everyone => true,
        ChannelAudience::Admins => false,
    }
}

/// Authorizes a user of this role to import, rename and remove GIFs, and
/// to enable or disable the library (F251, F252): admins only.
pub(crate) fn authorize_gif_library(role: Role) -> Result<(), Denied> {
    authorize(role, Action::ManageGifs)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ErrorCode, HistoryMode};

    use super::*;

    #[test]
    fn only_channels_open_to_all_feed_the_library() {
        for history in [HistoryMode::Full, HistoryMode::SinceJoin] {
            let open = ChannelPolicy {
                audience: ChannelAudience::Everyone,
                history,
            };
            let reserved = ChannelPolicy {
                audience: ChannelAudience::Admins,
                history,
            };
            assert!(feeds_gif_library(open));
            assert!(!feeds_gif_library(reserved));
        }
    }

    #[test]
    fn only_admins_manage_the_library() {
        assert!(authorize_gif_library(Role::Admin).is_ok());
        let denied = authorize_gif_library(Role::Member).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}
