use disvoice_protocol::{ChannelAction, ChannelType, ErrorCode};

use super::*;
use crate::channel_settings::fixtures::{lists, reserved};
use crate::rights::Powers;
use crate::rights::channel_fixtures::rules_with;
use crate::rights::direct::{Listing, Seat, seat_policy};
use crate::rights::fixtures::{EVERYONE, MEMBER};
use crate::rights::{HistoryFloor, authorize_files};

fn place() -> ChannelId {
    ChannelId::new(7).unwrap()
}

/// A voice channel where these lists are their own, the others open to everyone.
fn with(own: &[(ChannelAction, &[u64])]) -> ChannelPolicy {
    let given = |action| own.iter().find(|(named, _)| *named == action).copied();
    let all = ChannelAction::ALL.map(|action| given(action).unwrap_or((action, &[EVERYONE])));
    rules_with(ChannelType::Voice, lists(&all)).policy
}

fn hidden() -> ChannelPolicy {
    rules_with(ChannelType::Voice, reserved()).policy
}

fn member() -> Viewer {
    Viewer::new(Powers::member())
}

fn guest() -> Viewer {
    Viewer {
        guest: Some(place()),
        ..member()
    }
}

fn asks(viewer: Viewer, policy: ChannelPolicy, action: ChannelAction) -> Result<(), ErrorCode> {
    Ok(authorize_there(viewer, place(), policy, action)?)
}

/// F605: a channel that one does not see answers as one that does not exist,
/// whatever one asks, its own list open or not.
#[test]
fn nothing_is_done_where_one_does_not_see() {
    let open = with(&[(ChannelAction::View, &[])]);
    for policy in [hidden(), open] {
        for action in ChannelAction::ALL {
            let refused = asks(member(), policy, action);
            assert_eq!(refused, Err(ErrorCode::NotFound), "{action:?}");
        }
        for action in ChannelAction::ALL {
            let admin = Viewer::new(Powers::admin());
            assert_eq!(asks(admin, policy, action), Ok(()), "{action:?}");
        }
    }
}

/// F605, X199: each list closed alone stops its own action, and that of writing
/// the files and `@tous` with it; reacting is apart.
#[test]
fn a_file_and_everyone_need_to_write() {
    for closed in ChannelAction::ALL {
        let policy = with(&[(closed, &[])]);
        for action in ChannelAction::ALL {
            let written = matches!(
                action,
                ChannelAction::SendFiles | ChannelAction::MentionEveryone
            );
            let stopped = action == closed
                || closed == ChannelAction::View
                || (closed == ChannelAction::Write && written);
            let asked = asks(member(), policy, action);
            assert_eq!(asked.is_err(), stopped, "{closed:?} closed, {action:?}");
        }
    }
    let silent = with(&[(ChannelAction::Write, &[])]);
    let sends = |policy| authorize_files(member(), place(), policy).map_err(ErrorCode::from);
    // What is missing is writing, not the files.
    assert_eq!(sends(silent), Err(ErrorCode::Forbidden));
    let without_files = with(&[(ChannelAction::SendFiles, &[])]);
    assert_eq!(sends(without_files), Err(ErrorCode::FilesNotAllowed));
}

/// F110, D80, X198: a guest speaks, whatever the list, and keeps speaking if they
/// come to see the channel; the rest of the voice as their roles say, nothing of
/// the chat, which answers `forbidden` to who knows the channel.
#[test]
fn a_guest_speaks_and_has_nothing_of_the_chat() {
    let policy = with(&[
        (ChannelAction::View, &[]),
        (ChannelAction::Speak, &[]),
        (ChannelAction::Share, &[]),
        (ChannelAction::Webcam, &[MEMBER]),
    ]);
    for (action, expected) in [
        (ChannelAction::Speak, Ok(())),
        (ChannelAction::Share, Err(ErrorCode::Forbidden)),
        (ChannelAction::Webcam, Ok(())),
        (ChannelAction::Launch, Ok(())),
        (ChannelAction::Control, Ok(())),
        (ChannelAction::View, Err(ErrorCode::Forbidden)),
        (ChannelAction::Write, Err(ErrorCode::Forbidden)),
        (ChannelAction::React, Err(ErrorCode::Forbidden)),
        (ChannelAction::SendFiles, Err(ErrorCode::Forbidden)),
        (ChannelAction::MentionEveryone, Err(ErrorCode::Forbidden)),
    ] {
        assert_eq!(asks(guest(), policy, action), expected, "{action:?}");
    }
    let seen = with(&[
        (ChannelAction::View, &[EVERYONE]),
        (ChannelAction::Speak, &[]),
    ]);
    assert_eq!(asks(guest(), seen, ChannelAction::Speak), Ok(()));
    let invited_elsewhere = Viewer {
        guest: ChannelId::new(8).ok(),
        ..member()
    };
    let refused = asks(invited_elsewhere, policy, ChannelAction::Speak);
    assert_eq!(refused, Err(ErrorCode::NotFound));
}

/// F316: in a conversation, the roles and the lists say nothing.
#[test]
fn a_participant_writes_whatever_the_lists_say() {
    let user = UserId::new(1).unwrap();
    let policy = seat_policy(Seat {
        user,
        floor: HistoryFloor::BEGINNING,
        listing: Listing::Shown,
    });
    for (action, allowed) in [
        (ChannelAction::Write, true),
        (ChannelAction::React, true),
        (ChannelAction::SendFiles, true),
        (ChannelAction::MentionEveryone, false),
        (ChannelAction::Speak, false),
    ] {
        let asked = asks(Viewer::new(Powers::NONE), policy, action);
        assert_eq!(asked.is_ok(), allowed, "{action:?}");
    }
}
