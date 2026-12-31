//! Rights on the GIF library (F249, F251, F252): whose GIFs enter it, and
//! who manages it. Reading it is open to every session; sending one of its
//! GIFs is sending a file (`files`).

use disvoice_protocol::ChannelAudience;

use super::{Action, ChannelPolicy, Denied, Place, Powers, authorize};

/// Do the GIFs sent in a channel set by `policy` feed the library, and
/// count as sends of its GIFs (F249, F250)? Only in a channel of the layout
/// open to all the members, whatever its history; never in a conversation
/// (F317).
pub(crate) fn feeds_gif_library(policy: ChannelPolicy) -> bool {
    match (policy.place, policy.audience) {
        (Place::Layout, ChannelAudience::Everyone) => true,
        (Place::Layout, ChannelAudience::Admins) | (Place::Conversation(_), _) => false,
    }
}

/// Authorizes someone to import, rename and remove GIFs (F251, F598).
pub(crate) fn authorize_gifs(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageGifs)
}

/// Authorizes someone to enable or disable the library (F252): admins only.
pub(crate) fn authorize_gif_library(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageServer)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ErrorCode, HistoryMode, ServerRight};

    use super::*;

    #[test]
    fn only_channels_open_to_all_feed_the_library() {
        for history in [HistoryMode::Full, HistoryMode::SinceJoin] {
            let open = ChannelPolicy {
                audience: ChannelAudience::Everyone,
                history,
                place: Place::Layout,
            };
            let reserved = ChannelPolicy {
                audience: ChannelAudience::Admins,
                ..open
            };
            assert!(feeds_gif_library(open));
            assert!(!feeds_gif_library(reserved));
        }
    }

    /// F317: a GIF sent in a conversation never enters the library.
    #[test]
    fn conversations_never_feed_the_library() {
        let floor = crate::rights::HistoryFloor::new(0);
        let conversation = ChannelPolicy {
            place: Place::Conversation(floor),
            ..ChannelPolicy::default()
        };
        assert!(!feeds_gif_library(conversation));
    }

    /// F251, F252, F598: managing the GIFs is not switching the library.
    #[test]
    fn the_gifs_are_managed_by_right_and_the_library_by_the_admins() {
        for right in ServerRight::ALL {
            let powers = Powers::with(right);
            let manages = right == ServerRight::ManageGifs;
            assert_eq!(authorize_gifs(powers).is_ok(), manages, "{right:?}");
            assert!(authorize_gif_library(powers).is_err(), "{right:?}");
        }
        for allowed in [authorize_gifs, authorize_gif_library] {
            assert!(allowed(Powers::admin()).is_ok());
            let denied = allowed(Powers::member()).unwrap_err();
            assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
        }
    }
}
