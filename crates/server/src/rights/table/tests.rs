use std::sync::Arc;

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, ErrorCode, FilePolicy,
    HistoryMode, PlaybackPolicy, Position, Retention, SharePolicy, VideoKind, VoiceLeaveReason,
};

use super::*;
use crate::rights::playback::{LaunchLost, LaunchRefusal};

/// Table of this number, with these users and these channels, music and
/// videos on.
pub(crate) fn table_of(revision: u64, roles: &[(u64, Role)], layout: Layout) -> Arc<RightsTable> {
    let roles = roles.iter().map(|(id, role)| (user(*id), *role)).collect();
    let stored = StoredRights {
        roles,
        layout,
        playback: FeatureState::Enabled,
    };
    Arc::new(RightsTable::new(RightsRevision(revision), stored))
}

/// Text channel open to everyone.
pub(crate) fn channel_of(id: u64) -> ChannelInfo {
    ChannelInfo {
        id: place(id),
        category_id: None,
        name: ChannelName::new(format!("c{id}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience: ChannelAudience::Everyone,
        formatting: ChannelFormatting::Enabled,
        files: FilePolicy::default(),
        keep_files: Retention::default(),
        keep_messages: Retention::default(),
    }
}

/// Voice channel where these people send videos and launch.
pub(crate) fn voice_of(id: u64, video: SharePolicy, playback: PlaybackPolicy) -> ChannelInfo {
    ChannelInfo {
        kind: ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share: video,
            webcam: video,
            playback,
        },
        ..channel_of(id)
    }
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn place(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

const MEMBER: u64 = 1;
const ADMIN: u64 = 2;
const UNKNOWN: u64 = 9;

/// Channel 1 text, 2 voice, 3 voice reserved to admins, 4 voice where only
/// the admins send videos and launch.
fn table() -> Arc<RightsTable> {
    let everyone = |id| voice_of(id, SharePolicy::Everyone, PlaybackPolicy::Everyone);
    let reserved = ChannelInfo {
        audience: ChannelAudience::Admins,
        ..everyone(3)
    };
    let layout = Layout {
        categories: Vec::new(),
        channels: vec![
            channel_of(1),
            everyone(2),
            reserved,
            voice_of(4, SharePolicy::Admins, PlaybackPolicy::Admins),
        ],
    };
    table_of(1, &[(MEMBER, Role::Member), (ADMIN, Role::Admin)], layout)
}

#[test]
fn an_unknown_identity_or_channel_has_no_right() {
    let table = table();
    let unknown = user(UNKNOWN);
    assert_eq!(table.role_of(unknown), None);
    assert_eq!(table.may_join(unknown, place(2)), Err(ErrorCode::NotFound));
    let sends = table.may_send_video(unknown, place(2), VideoKind::Share);
    assert_eq!(sends, Err(ErrorCode::Forbidden));
    let launches = table.may_launch(unknown, place(2));
    assert_eq!(launches, Err(LaunchLost::Refused(LaunchRefusal::Forbidden)));
    for guest in [false, true] {
        let lost = table.lost_seat(unknown, place(2), guest);
        assert_eq!(lost, Some(VoiceLeaveReason::Restricted));
    }
    // Not even over what is one's own.
    let own = table.authorize(unknown, Action::DeleteMessage(super::super::Ownership::Own));
    assert_eq!(own.unwrap_err().role, None);
    assert_eq!(
        table.may_join(user(ADMIN), place(9)),
        Err(ErrorCode::NotFound)
    );
    let launches = table.may_launch(user(ADMIN), place(9));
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

/// F110, F111: the right first, then the channel; a member is a guest where
/// they would not see the channel.
#[test]
fn an_admin_moves_a_member_as_a_guest_of_a_reserved_channel() {
    let table = table();
    let moves = |by, who, channel| table.may_move(user(by), user(who), place(channel));
    assert_eq!(moves(ADMIN, MEMBER, 2), Ok(false));
    assert_eq!(moves(ADMIN, MEMBER, 3), Ok(true));
    assert_eq!(moves(ADMIN, MEMBER, 1), Err(ErrorCode::InvalidState));
    assert_eq!(moves(ADMIN, MEMBER, 9), Err(ErrorCode::NotFound));
    assert_eq!(moves(ADMIN, UNKNOWN, 2), Err(ErrorCode::InvalidState));
    for (by, who) in [(MEMBER, ADMIN), (ADMIN, ADMIN), (UNKNOWN, MEMBER)] {
        assert_eq!(moves(by, who, 9), Err(ErrorCode::Forbidden), "{by} {who}");
    }
}

/// F119, F469, F541, F542: videos and launches follow the settings of the
/// channel, and the switch of the server.
#[test]
fn videos_and_launches_follow_the_channel() {
    let table = table();
    let sends = |id, channel| table.may_send_video(user(id), place(channel), VideoKind::Webcam);
    assert_eq!(sends(MEMBER, 2), Ok(()));
    assert_eq!(sends(MEMBER, 4), Err(ErrorCode::Forbidden));
    assert_eq!(sends(ADMIN, 4), Ok(()));
    let launches = |id, channel| table.may_launch(user(id), place(channel)).is_ok();
    assert_eq!([launches(MEMBER, 2), launches(MEMBER, 4)], [true, false]);
    assert_eq!([launches(ADMIN, 2), launches(ADMIN, 4)], [true, true]);
    assert!(!launches(ADMIN, 1), "a text channel");
    let off = StoredRights {
        playback: FeatureState::Disabled,
        ..table.stored.clone()
    };
    let off = RightsTable::new(RightsRevision(2), off);
    let refused = LaunchLost::Refused(LaunchRefusal::Disabled);
    assert_eq!(off.may_launch(user(ADMIN), place(2)), Err(refused));
}
