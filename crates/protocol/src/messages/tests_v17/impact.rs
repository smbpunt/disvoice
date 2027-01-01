//! Agreements (F596, F609, F614): the refusal that says what a change would
//! do, and the requests that carry the agreement.

use super::settings::role_ids;
use super::*;

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn hex(byte: &str) -> String {
    byte.repeat(32)
}

fn refusal(kind: ImpactKind) -> ServerMessage {
    let impact = Impact {
        id: ImpactId::from_bytes([0xab; 32]),
        kind,
    };
    ServerMessage::Error {
        request_id: Some(RequestId(3)),
        error: ErrorCode::ConfirmationRequired {
            impact: Box::new(impact),
        },
    }
}

/// Every request that may ask first carries what was agreed to: absent, it is
/// refused, never read as an agreement nor as the want of one.
#[test]
fn each_request_that_asks_first_carries_the_agreement() {
    let (role_id, channel_id) = (role(5), channel(2));
    let category_id = CategoryId::new(1).unwrap();
    let scope = SettingsScope::Category { category_id };
    let given = ImpactId::from_bytes([0xab; 32]);
    for (confirmed, written) in [(None, json!(null)), (Some(given), json!(hex("ab")))] {
        let requests = [
            ClientMessage::MoveChannel {
                channel_id,
                category_id: None,
                position: Position(0),
                confirmed,
            },
            ClientMessage::DeleteCategory {
                category_id,
                confirmed,
            },
            ClientMessage::Settings(SettingsRequest::SetSetting {
                scope,
                value: SettingValue::KeepFiles {
                    keep_files: Retention::Days7,
                },
                confirmed,
            }),
            ClientMessage::Settings(SettingsRequest::ResetSetting {
                scope,
                key: SettingKey::KeepFiles,
                confirmed,
            }),
            ClientMessage::Settings(SettingsRequest::ResetSettings { scope, confirmed }),
            ClientMessage::Roles(RoleRequest::SetRoleParent {
                role_id,
                parent_id: role(4),
                confirmed,
            }),
            ClientMessage::Roles(RoleRequest::DeleteRole { role_id, confirmed }),
        ];
        for message in requests {
            let frame = ClientFrame {
                request_id: RequestId(1),
                message: message.clone(),
            };
            let frame = serde_json::to_value(&frame).unwrap();
            assert_eq!(frame["confirmed"], written, "{message:?}");
            assert_eq!(read_client(frame.clone()).unwrap(), message);
            assert!(read_client(without(&frame, "confirmed")).is_err());
        }
    }
}

/// F609, F614: channels that open and channels kept for less time, in one
/// impact.
#[test]
fn the_channels_of_an_impact_have_this_shape() {
    let opened = ViewChange {
        channel_id: channel(2),
        before: role_ids(&[]),
        after: role_ids(&[4, 7]),
    };
    let kept = |keep_files| Kept {
        keep_files,
        keep_messages: Retention::Forever,
    };
    let shortened = KeepChange {
        channel_id: channel(3),
        before: kept(Retention::Forever),
        after: kept(Retention::Days7),
    };
    let kind = ImpactKind::Channels {
        opened: ViewChanges {
            channels: BoundedList::new(vec![opened]).unwrap(),
            total: 1,
        },
        shortened: KeepChanges {
            channels: BoundedList::new(vec![shortened]).unwrap(),
            total: 60,
        },
        leaving: CleanupCount {
            messages: 4,
            files: 2,
            bytes: 1_000,
        },
    };
    let expected = json!({
        "type": "error", "request_id": 3,
        "error": {"code": "confirmation_required", "impact": {
            "id": hex("ab"), "kind": "channels",
            "opened": {"channels": [{"channel_id": 2, "before": [], "after": [4, 7]}],
                       "total": 1},
            "shortened": {"channels": [{"channel_id": 3,
                "before": {"keep_files": "forever", "keep_messages": "forever"},
                "after": {"keep_files": "days_7", "keep_messages": "forever"}}],
                "total": 60},
            "leaving": {"messages": 4, "files": 2, "bytes": 1_000}}}});
    assert_json(refusal(kind), expected);
}

/// F596.
#[test]
fn the_impact_of_a_deleted_role_has_this_shape() {
    let closed = ViewChange {
        channel_id: channel(2),
        before: role_ids(&[7]),
        after: role_ids(&[]),
    };
    let kind = ImpactKind::RoleDeleted {
        role_id: role(7),
        holders: MemberCount::new(3).unwrap(),
        closed: ViewChanges {
            channels: BoundedList::new(vec![closed]).unwrap(),
            total: 1,
        },
    };
    let expected = json!({
        "type": "error", "request_id": 3,
        "error": {"code": "confirmation_required", "impact": {
            "id": hex("ab"), "kind": "role_deleted", "role_id": 7, "holders": 3,
            "closed": {"channels": [{"channel_id": 2, "before": [7], "after": []}],
                       "total": 1}}}});
    assert_json(refusal(kind), expected);
}

/// 50 channels listed at most, all the roles in each of them: well under a
/// frame.
#[test]
fn the_heaviest_impact_fits_in_a_frame() {
    // Identifiers given one after the other: a server never counts that far.
    let all: Vec<u64> = (0..MAX_ROLES as u64).map(|rank| 99_999 - rank).collect();
    let listed = MAX_IMPACT_CHANNELS as u64;
    let view = |rank| ViewChange {
        channel_id: channel(99_999 - rank),
        before: role_ids(&all),
        after: role_ids(&all),
    };
    let kept = Kept {
        keep_files: Retention::Days365,
        keep_messages: Retention::Days365,
    };
    let keep = |rank| KeepChange {
        channel_id: channel(99_999 - rank),
        before: kept,
        after: kept,
    };
    assert!(BoundedList::<ViewChangesRule>::new((0..=listed).map(view).collect()).is_err());
    let kind = ImpactKind::Channels {
        opened: ViewChanges {
            channels: BoundedList::new((0..listed).map(view).collect()).unwrap(),
            total: u32::MAX,
        },
        shortened: KeepChanges {
            channels: BoundedList::new((0..listed).map(keep).collect()).unwrap(),
            total: u32::MAX,
        },
        leaving: CleanupCount {
            messages: u64::MAX,
            files: u64::MAX,
            bytes: u64::MAX,
        },
    };
    let size = serde_json::to_string(&refusal(kind)).unwrap().len();
    println!("heaviest impact: {size} bytes");
    assert!(size < MAX_FRAME_BYTES, "{size} bytes");
}
