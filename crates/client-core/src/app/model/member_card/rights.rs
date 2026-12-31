//! What a card offers (F310, F378), decided in one place from what the
//! client sees, with the server's rules: my own card offers "Edit my
//! profile" only; another's offers "Send a direct message" (unless the
//! server disables direct messages, F340), « Bloquer » or « Débloquer »
//! and the local volume, and what my rights let me do to them. Moving and removing from
//! voice need the member in voice; the microphone cut and the kick need
//! them seen connected: an Invisible
//! out of voice is not, and nothing tells them apart from an offline
//! member (F286, F309). The server stays the judge.

use disvoice_protocol::{DirectAvailability, FeatureState, Profile, UserId};

use crate::state::Role;

use super::MemberCard;
use crate::state::ServerState;
use crate::state::rights::MemberGesture;

/// Action a card can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardAction {
    /// "Edit my profile", on my own card.
    EditMine,
    /// "Send a direct message", on another's card (F378), greyed as
    /// [`direct_availability`] says.
    SendDirect,
    /// « Bloquer » or « Débloquer », on another's card (F335).
    Block,
    /// Local volume of another member (F24), even offline (C7).
    Volume,
    /// Cut or restore the microphone: the cut outlives voice (F109).
    Mute,
    /// Move, remove from voice.
    Voice,
    /// Kick from the server.
    Kick,
    /// Ban.
    Ban,
    /// Give this role.
    Role(Role),
    /// Change the nickname (F283).
    Rename,
    /// Clear the tagline (F296).
    ClearTagline,
    /// Remove a link (F296).
    RemoveLink,
    /// Remove the picture (F302).
    RemoveAvatar,
}

/// Whose card it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Mine.
    Mine,
    /// Another member's.
    Other,
}

/// What the client sees of the member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    /// Not in the online list: offline, or Invisible out of voice.
    Offline,
    /// In the online list, out of voice.
    Online,
    /// In a voice channel.
    InVoice,
}

impl Seen {
    /// What the user of `state` sees of `user`.
    pub(crate) fn of(state: &ServerState, user: UserId) -> Self {
        if state.voice_channel_of(user).is_some() {
            Self::InVoice
        } else if state.users().iter().any(|online| online.user_id == user) {
            Self::Online
        } else {
            Self::Offline
        }
    }
}

impl Whose {
    /// Whose card of `user` it is for the user of `state`.
    pub(crate) fn of(state: &ServerState, user: UserId) -> Self {
        if state.user_id() == user {
            Self::Mine
        } else {
            Self::Other
        }
    }
}

/// What the open `card` offers now, on its server's `state`.
pub(crate) fn card_actions(card: &MemberCard, state: &ServerState) -> Vec<CardAction> {
    let whose = Whose::of(state, card.user);
    let seen = Seen::of(state, card.user);
    let profile = card.profile.profile();
    let their_role = role_of(card.user, profile, state);
    let direct = state.features().direct_messages;
    let told = profile.map(|profile| &profile.standing);
    let may = |gesture| state.may_on_known(card.user, told, gesture);
    offered(may, (whose, seen, their_role), profile, direct)
}

/// What "Send a direct message" can do (F339, F378): what the server
/// computed for me in the profile read; before it has come, the server
/// will judge.
pub(crate) fn direct_availability(card: &MemberCard) -> DirectAvailability {
    card.profile
        .profile()
        .map_or(DirectAvailability::Available, |profile| profile.direct)
}

/// Role of `user`: the profile's, otherwise the online list's.
fn role_of(user: UserId, profile: Option<&Profile>, state: &ServerState) -> Option<Role> {
    profile
        .map(|profile| Role::of(&profile.standing))
        .or_else(|| {
            let online = state.users().iter().find(|online| online.user_id == user);
            online.map(|online| Role::of(&online.standing))
        })
}

/// Actions offered, in the order of the card, from what I may do to the
/// member, whose card it is, what is seen of the member and their role if
/// known; `profile` is the one read by `fetch_profile`, if it has come;
/// `direct`, whether the server enables direct messages.
fn offered(
    may: impl Fn(MemberGesture) -> bool,
    (whose, seen, their_role): (Whose, Seen, Option<Role>),
    profile: Option<&Profile>,
    direct: FeatureState,
) -> Vec<CardAction> {
    if whose == Whose::Mine {
        return vec![CardAction::EditMine];
    }
    let mut actions = match direct {
        FeatureState::Enabled => vec![CardAction::SendDirect],
        FeatureState::Disabled => Vec::new(),
    };
    actions.extend([CardAction::Block, CardAction::Volume]);
    let connected = seen != Seen::Offline;
    // The other of the two roles.
    let role = their_role.map(|role| match role {
        Role::Admin => Role::Member,
        Role::Member => Role::Admin,
    });
    let tagline = profile.is_some_and(|profile| profile.tagline.is_some());
    let links = profile.is_some_and(|profile| !profile.links.as_slice().is_empty());
    let picture = profile.is_some_and(|profile| profile.avatar.is_some());
    let gestures = [
        (connected.then_some(CardAction::Mute), MemberGesture::Mute),
        (
            (seen == Seen::InVoice).then_some(CardAction::Voice),
            MemberGesture::MoveVoice,
        ),
        (connected.then_some(CardAction::Kick), MemberGesture::Kick),
        (Some(CardAction::Ban), MemberGesture::Ban),
        (role.map(CardAction::Role), MemberGesture::GiveRole),
        (Some(CardAction::Rename), MemberGesture::Rename),
        (
            tagline.then_some(CardAction::ClearTagline),
            MemberGesture::CleanProfile,
        ),
        (
            links.then_some(CardAction::RemoveLink),
            MemberGesture::CleanProfile,
        ),
        (
            picture.then_some(CardAction::RemoveAvatar),
            MemberGesture::CleanProfile,
        ),
    ];
    let allowed = gestures.into_iter().filter(|(_, gesture)| may(*gesture));
    actions.extend(allowed.filter_map(|(action, _)| action));
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes(_: MemberGesture) -> bool {
        true
    }

    fn no(_: MemberGesture) -> bool {
        false
    }

    /// F310, F286, F309: the actions follow my rights, whose card it is
    /// and what is seen of the member, never more.
    #[test]
    fn actions_follow_role_owner_and_presence() {
        use CardAction::{Ban, Block, EditMine, Kick, Mute, Rename, SendDirect, Voice, Volume};
        use FeatureState::Enabled;
        for right in [no as fn(MemberGesture) -> bool, yes] {
            for seen in [Seen::Offline, Seen::Online, Seen::InVoice] {
                let mine = offered(right, (Whose::Mine, seen, None), None, Enabled);
                assert_eq!(mine, [EditMine]);
            }
        }
        let other = (Whose::Other, Seen::InVoice, Some(Role::Member));
        assert_eq!(
            offered(no, other, None, Enabled),
            [SendDirect, Block, Volume]
        );
        let admin = |seen| offered(yes, (Whose::Other, seen, None), None, Enabled);
        assert_eq!(
            admin(Seen::InVoice),
            [SendDirect, Block, Volume, Mute, Voice, Kick, Ban, Rename]
        );
        assert_eq!(
            admin(Seen::Online),
            [SendDirect, Block, Volume, Mute, Kick, Ban, Rename]
        );
        assert_eq!(
            admin(Seen::Offline),
            [SendDirect, Block, Volume, Ban, Rename]
        );
        // The role known, even without the profile, gives its opposite.
        let known = offered(
            yes,
            (Whose::Other, Seen::Online, Some(Role::Admin)),
            None,
            Enabled,
        );
        assert!(known.contains(&CardAction::Role(Role::Member)));
    }

    /// F340, F378: direct messages disabled, "Send a direct message" is
    /// absent; « Bloquer » stays, the server still serves it.
    #[test]
    fn disabled_direct_messages_take_the_button_away() {
        let other = (Whose::Other, Seen::Online, Some(Role::Member));
        let offered = offered(no, other, None, FeatureState::Disabled);
        assert_eq!(offered, [CardAction::Block, CardAction::Volume]);
    }
}
