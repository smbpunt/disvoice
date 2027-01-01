//! Rights on the GIF library (F249, F251, F252): whose GIFs enter it, and
//! who reads and manages it. Sending one of its GIFs is sending a file
//! (`files`).

use disvoice_protocol::ServerRight;

use super::channels::Library;
use super::{
    Action, ChannelPolicy, Channels, Denied, Place, Powers, Viewer, authorize, authorize_files,
};

/// Do the GIFs sent in a channel set by `policy` feed the library, and
/// count as sends of its GIFs (F249, F250)? Only in a channel open to everyone,
/// or to all those who see the channels of the server (X205), whatever its
/// history; never in a conversation (F317).
pub(crate) fn feeds_gif_library(policy: ChannelPolicy) -> bool {
    match (policy.place, policy.library) {
        (Place::Layout, Library::Fed) => true,
        (Place::Layout, Library::Apart) | (Place::Conversation(_), _) => false,
    }
}

/// Authorizes `viewer` to browse the library (F250): they may send a file in
/// some channel, or in their private messages, which those who see the members
/// have (F317); or they manage the GIFs.
pub(crate) fn authorize_gif_browsing(viewer: Viewer, channels: &Channels) -> Result<(), Denied> {
    let writes = viewer.powers.server(ServerRight::SeeMembers).is_allowed();
    let sends = || {
        let mut channels = channels.iter();
        channels.any(|(channel, rules)| authorize_files(viewer, channel.id, rules.policy).is_ok())
    };
    if writes || sends() {
        return Ok(());
    }
    authorize_gifs(viewer.powers)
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
    use disvoice_protocol::{ChannelAction, ChannelType, ErrorCode, HistoryMode};

    use super::*;
    use crate::channel_settings::fixtures::{channel, list, lists, open_layout, reserved};
    use crate::channel_settings::{Inherited, OwnSettings};
    use crate::rights::HistoryFloor;
    use crate::rights::channel_fixtures::{channels_of, open_channels};
    use crate::rights::fixtures::{EVERYONE, MEMBER, Rank, powers};

    /// Do the GIFs of a channel seen by `channel` enter the library, on a server
    /// whose channels are seen by `server`?
    fn feeds(server: &[u64], channel_list: Option<&[u64]>) -> bool {
        let view = ChannelAction::View;
        let own = channel_list.map(|roles| lists(&[(view, roles)]));
        let own = own.unwrap_or_default();
        let mut layout = open_layout(vec![channel(1, ChannelType::Text, own)]);
        let defaults = &mut layout.defaults.allowed;
        *defaults.get_mut(view) = list(server);
        let channels = channels_of(layout);
        let (_, rules) = channels.iter().next().unwrap();
        feeds_gif_library(rules.policy)
    }

    /// F249, X205: the library is fed by the channels open to everyone or to
    /// those who see the channels of the server.
    #[test]
    fn only_channels_open_to_all_feed_the_library() {
        let some_role = 10;
        for (server, own, fed) in [
            (&[MEMBER][..], None, true),
            (&[MEMBER], Some(&[EVERYONE][..]), true),
            (&[MEMBER], Some(&[MEMBER, some_role]), true),
            (&[MEMBER], Some(&[some_role]), false),
            (&[MEMBER], Some(&[]), false),
            (&[EVERYONE], Some(&[MEMBER]), false),
            // Only the admins see the channels of the server.
            (&[], None, false),
            (&[], Some(&[MEMBER]), false),
            (&[], Some(&[EVERYONE]), true),
        ] {
            assert_eq!(feeds(server, own), fed, "{server:?} {own:?}");
        }
    }

    #[test]
    fn the_history_of_a_channel_does_not_count() {
        for history in [HistoryMode::Full, HistoryMode::SinceJoin] {
            let history = Inherited::Own(history);
            let own = [OwnSettings::default(), reserved()];
            let fed = own.map(|own| {
                let own = OwnSettings { history, ..own };
                let channels = open_channels(vec![channel(1, ChannelType::Text, own)]);
                let (_, rules) = channels.iter().next().unwrap();
                feeds_gif_library(rules.policy)
            });
            assert_eq!(fed, [true, false]);
        }
    }

    /// F250: browsed by those who can send a file somewhere, or who manage the
    /// library; a channel that one does not see counts for nothing.
    #[test]
    fn the_library_is_browsed_by_those_who_send_files() {
        let files = ChannelAction::SendFiles;
        let browses = |rank, own: OwnSettings| {
            let channels = open_channels(vec![channel(1, ChannelType::Text, own)]);
            let viewer = Viewer::new(powers(rank), HistoryFloor::default());
            authorize_gif_browsing(viewer, &channels).is_ok()
        };
        let see_members = Rank::With(ServerRight::SeeMembers);
        let gifs = Rank::With(ServerRight::ManageGifs);
        let bans = Rank::With(ServerRight::ManageMembers);
        let hidden = || lists(&[(ChannelAction::View, &[]), (files, &[EVERYONE])]);
        assert!(browses(Rank::Visitor, OwnSettings::default()));
        assert!(!browses(Rank::Visitor, lists(&[(files, &[MEMBER])])));
        assert!(!browses(Rank::Visitor, hidden()));
        assert!(!browses(bans, hidden()));
        // Members have private messages (F317).
        for rank in [Rank::Member, see_members, gifs, Rank::Admin] {
            assert!(browses(rank, hidden()), "{rank:?}");
        }
        let nobody = Viewer::new(Powers::NONE, HistoryFloor::default());
        let open = open_channels(vec![channel(1, ChannelType::Text, OwnSettings::default())]);
        assert!(authorize_gif_browsing(nobody, &open).is_err());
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
