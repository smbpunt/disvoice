use std::collections::HashSet;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelAction, ChannelType, ErrorCode, ServerRight, VideoKind, VoiceLeaveReason,
};

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, lists, open_layout, reserved};
use crate::rights::fixtures::{Rank, roles_of};
use crate::rights::playback::{LaunchLost, LaunchRefusal};
use crate::rights::{Gesture, HistoryFloor, Ownership, Sight};
use crate::server_info::Layout;

/// Table of this number, with these users and these channels, music and
/// videos on.
pub(crate) fn table_of(revision: u64, ranks: &[(u64, Rank)], layout: Layout) -> Arc<RightsTable> {
    table_since(revision, ranks, layout, &[])
}

/// The same, where these users read the channels they see from this floor, and
/// the others from the beginning.
pub(crate) fn table_since(
    revision: u64,
    ranks: &[(u64, Rank)],
    layout: Layout,
    floors: &[(u64, u64)],
) -> Arc<RightsTable> {
    let roles = Arc::new(roles_of(ranks));
    let channels = Arc::new(Channels::new(layout, &roles));
    let sight = Sight {
        roles: &roles,
        channels: &channels,
    };
    let seen = Accesses::default().change_to(sight, &HashSet::new()).gained;
    let access = seen.into_iter().map(|(channel, user)| {
        let floor = floors.iter().find(|(known, _)| *known == user.get());
        let floor = floor.map_or(0, |(_, floor)| *floor);
        ((channel, user), HistoryFloor::new(floor))
    });
    let stored = StoredRights {
        access: Arc::new(Accesses::of(access)),
        channels,
        roles,
        playback: FeatureState::Enabled,
    };
    Arc::new(RightsTable::new(RightsRevision(revision), stored))
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn place(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

const MEMBER: u64 = 1;
const ADMIN: u64 = 2;
/// Moderates the voice, and nothing else.
const MODERATOR: u64 = 3;
const UNKNOWN: u64 = 9;

/// Channel 1 text, 2 voice, 3 voice reserved to admins, 4 voice where only
/// the admins send videos and launch.
fn table() -> Arc<RightsTable> {
    let voice = |id, own| channel(id, ChannelType::Voice, own);
    let to_admins = [
        ChannelAction::Share,
        ChannelAction::Webcam,
        ChannelAction::Launch,
    ];
    let layout = open_layout(vec![
        channel(1, ChannelType::Text, OwnSettings::default()),
        voice(2, OwnSettings::default()),
        voice(3, reserved()),
        voice(4, lists(&to_admins.map(|action| (action, &[][..])))),
    ]);
    let moderator = Rank::With(ServerRight::ModerateVoice);
    let ranks = [
        (MEMBER, Rank::Member),
        (ADMIN, Rank::Admin),
        (MODERATOR, moderator),
    ];
    table_of(1, &ranks, layout)
}

#[test]
fn an_unknown_identity_or_channel_has_no_right() {
    let table = table();
    let unknown = user(UNKNOWN);
    assert_eq!(table.powers_of(unknown), None);
    assert_eq!(table.may_join(unknown, place(2)), Err(ErrorCode::NotFound));
    let sends = table.may_send_video((unknown, false), place(2), VideoKind::Share);
    assert_eq!(sends, Err(ErrorCode::Forbidden));
    let launches = table.may_launch((unknown, false), place(2));
    assert_eq!(launches, Err(LaunchLost::Refused(LaunchRefusal::Forbidden)));
    for guest in [false, true] {
        let lost = table.lost_seat(unknown, place(2), guest);
        assert_eq!(lost, Some(VoiceLeaveReason::Restricted));
    }
    // Not even over what is one's own.
    let own = table.authorize(unknown, Action::EditMessage(Ownership::Own));
    assert_eq!(own.unwrap_err().why, WhyNot::UnknownIdentity);
    assert_eq!(
        table.may_join(user(ADMIN), place(9)),
        Err(ErrorCode::NotFound)
    );
    let launches = table.may_launch((user(ADMIN), false), place(9));
    assert_eq!(launches, Err(LaunchLost::NoChannel));
    // The table of the start knows nobody.
    let empty = RightsTable::default();
    assert_eq!(
        empty.may_join(user(ADMIN), place(2)),
        Err(ErrorCode::NotFound)
    );
}

/// A hidden channel answers as one that does not exist, before being text.
#[test]
fn a_voice_channel_one_sees_can_be_joined() {
    let table = table();
    let joins = |id, channel| table.may_join(user(id), place(channel));
    assert_eq!(joins(MEMBER, 1), Err(ErrorCode::InvalidState));
    assert_eq!(joins(MEMBER, 2), Ok(()));
    assert_eq!(joins(MEMBER, 3), Err(ErrorCode::NotFound));
    assert_eq!(joins(ADMIN, 3), Ok(()));
}

/// F110, F136: hidden from its occupant, `restricted`; gone, `deleted`, guest
/// or not.
#[test]
fn a_seat_is_lost_with_its_channel() {
    let table = table();
    let lost = |id, channel, guest| table.lost_seat(user(id), place(channel), guest);
    assert_eq!(lost(MEMBER, 2, false), None);
    assert_eq!(lost(MEMBER, 3, false), Some(VoiceLeaveReason::Restricted));
    assert_eq!(lost(MEMBER, 3, true), None);
    assert_eq!(lost(ADMIN, 3, false), None);
    for guest in [false, true] {
        assert_eq!(lost(ADMIN, 9, guest), Some(VoiceLeaveReason::Deleted));
    }
}

/// F110, F111, F600: the right first, then the channels; a member is a guest
/// where they would not see the channel.
#[test]
fn an_admin_moves_a_member_as_a_guest_of_a_reserved_channel() {
    let table = table();
    let moves = |by, who, channel| {
        let target = (user(who), (who != UNKNOWN).then(|| place(2)));
        table.may_move((user(by), None), target, place(channel))
    };
    assert_eq!(moves(ADMIN, MEMBER, 2), Ok(false));
    assert_eq!(moves(ADMIN, MEMBER, 3), Ok(true));
    assert_eq!(moves(ADMIN, MEMBER, 1), Err(ErrorCode::InvalidState));
    assert_eq!(moves(ADMIN, MEMBER, 9), Err(ErrorCode::NotFound));
    assert_eq!(moves(ADMIN, UNKNOWN, 2), Err(ErrorCode::InvalidState));
    for (by, who) in [(MEMBER, ADMIN), (ADMIN, ADMIN), (UNKNOWN, MEMBER)] {
        assert_eq!(moves(by, who, 9), Err(ErrorCode::Forbidden), "{by} {who}");
    }
}

/// F600: a moderator acts from the outside in the channels they see, not
/// in that where they are a guest; elsewhere, their target answers like
/// someone out of the voice, whatever the gesture.
#[test]
fn a_moderator_acts_only_in_the_channels_they_see() {
    let table = table();
    let by = |seat: Option<u64>| (user(MODERATOR), seat.map(place));
    let target = |seat: Option<u64>| (user(MEMBER), seat.map(place));
    for gesture in [
        Gesture::Mute,
        Gesture::Move,
        Gesture::RemoveFromVoice,
        Gesture::StopVideo,
    ] {
        let acts = |by, target| {
            let done = table.act_in_voice(by, target, gesture);
            done.map(|_| ()).map_err(ErrorCode::from)
        };
        let elsewhere = acts(by(None), target(None));
        let away = match gesture {
            Gesture::StopVideo => ErrorCode::NotFound,
            _ => ErrorCode::InvalidState,
        };
        assert_eq!(elsewhere, Err(away), "{gesture:?}");
        assert_eq!(acts(by(None), target(Some(2))), Ok(()), "{gesture:?}");
        assert_eq!(acts(by(None), target(Some(3))), elsewhere, "{gesture:?}");
        assert_eq!(acts(by(Some(3)), target(Some(3))), elsewhere);
        let admin = acts((user(ADMIN), None), target(Some(3)));
        assert_eq!(admin, Ok(()), "{gesture:?}");
    }
    // The channel of destination is one they see too.
    let moves = |channel| table.may_move(by(None), target(Some(2)), place(channel));
    assert_eq!(moves(4), Ok(false));
    assert_eq!(moves(3), Err(ErrorCode::NotFound));
    assert_eq!(moves(9), Err(ErrorCode::NotFound));
    // Nobody is brought where one is only a guest.
    let joined = table.may_move(by(Some(3)), target(Some(2)), place(3));
    assert_eq!(joined, Err(ErrorCode::NotFound));
}

/// F119, F469, F541, F542: videos and launches follow the settings of the
/// channel, and the switch of the server.
#[test]
fn videos_and_launches_follow_the_channel() {
    let table = table();
    let sends =
        |id, channel| table.may_send_video((user(id), false), place(channel), VideoKind::Webcam);
    assert_eq!(sends(MEMBER, 2), Ok(()));
    assert_eq!(sends(MEMBER, 4), Err(ErrorCode::Forbidden));
    assert_eq!(sends(ADMIN, 4), Ok(()));
    let launches = |id, channel| table.may_launch((user(id), false), place(channel)).is_ok();
    assert_eq!([launches(MEMBER, 2), launches(MEMBER, 4)], [true, false]);
    assert_eq!([launches(ADMIN, 2), launches(ADMIN, 4)], [true, true]);
    assert!(!launches(ADMIN, 1), "a text channel");
    let off = StoredRights {
        playback: FeatureState::Disabled,
        ..table.stored.clone()
    };
    let off = RightsTable::new(RightsRevision(2), off);
    let refused = LaunchLost::Refused(LaunchRefusal::Disabled);
    assert_eq!(off.may_launch((user(ADMIN), false), place(2)), Err(refused));
}
