//! Rights of requests that target a message by its identifier
//! (reactions and pins): reading goes before the role, and the guest
//! of a reserved channel does not tell an existing message from an
//! unknown identifier. Same scenarios in memory and in SQLite.

use disvoice_protocol::{Emoji, ErrorCode};

use super::*;
use crate::chat::pins::store::{pin, pins, unpin};
use crate::chat::reactions::store::{add, clear, reactors, remove};

/// Error code of the six requests addressed by `message_id`, in order:
/// `add_reaction`, `remove_reaction`, `clear_reaction`, `fetch_reactors`,
/// `pin_message`, `unpin_message`.
fn answers<S: Store>(store: &mut S, who: Requester, id: MessageId) -> Vec<Result<(), ErrorCode>> {
    let thumbs = Emoji::new("👍").unwrap();
    let code = |result: Result<(), ChatError>| result.map_err(ErrorCode::from);
    vec![
        code(add(store, who, id, thumbs).map(drop)),
        code(remove(store, who, id, thumbs).map(drop)),
        code(clear(store, who, id, thumbs).map(drop)),
        code(reactors(store, who, id, thumbs).map(drop)),
        code(pin(store, who, id).map(drop)),
        code(unpin(store, who, id).map(drop)),
    ]
}

/// F110: the voice guest of a reserved channel receives `not_found` for a
/// message of this chat as for an unknown identifier, whatever their
/// supposed role; `fetch_pins`, which names the channel, answers `forbidden`.
fn a_guest_cannot_tell_messages_apart<S: Setup>(mut store: S) {
    let (alice, bob, _, _) = prepare(&mut store);
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let secret = post(&mut store, admin(bob), reserved, "secret").id;
    pin(&mut store, admin(bob), secret).unwrap();
    let guest = Requester {
        viewer: Viewer {
            guest: Some(reserved),
            ..member(alice).viewer
        },
        ..member(alice)
    };
    let unknown = MessageId::new(999).unwrap();
    let existing = answers(&mut store, guest, secret);
    assert_eq!(existing, vec![Err(ErrorCode::NotFound); 6]);
    assert_eq!(existing, answers(&mut store, guest, unknown));
    let listed = pins(&store, guest, reserved, None).map(drop);
    assert_eq!(listed.map_err(ErrorCode::from), Err(ErrorCode::Forbidden));
    assert!(store.reactions_of(secret).unwrap().is_empty());
    assert_eq!(store.pinned_count(reserved).unwrap(), 1);
}

/// F210, F217: a member who removes a reaction for everyone or unpins
/// receives `not_found` for a message they do not read (under their floor,
/// reserved channel) and `forbidden` only for a message they read.
fn a_member_reads_before_his_role_counts<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let secret = post(&mut store, admin(bob), reserved, "secret").id;
    let old = post(&mut store, member(alice), channel, "avant carol").id;
    let carol = create_user(&mut store, 3, "carol");
    let carol = Requester {
        user_id: carol.id,
        viewer: viewer(Powers::member(), carol.history_floor),
        now: Timestamp(0),
    };
    let seen = post(&mut store, member(alice), channel, "après carol").id;
    let thumbs = Emoji::new("👍").unwrap();
    for id in [secret, old, seen] {
        add(&mut store, admin(bob), id, thumbs).unwrap();
        pin(&mut store, admin(bob), id).unwrap();
    }
    let refused = |store: &mut S, id| {
        let cleared = clear(store, carol, id, thumbs).map(drop);
        let unpinned = unpin(store, carol, id).map(drop);
        vec![cleared, unpinned]
            .into_iter()
            .map(|result| result.map_err(ErrorCode::from))
            .collect::<Vec<_>>()
    };
    let not_found = vec![Err(ErrorCode::NotFound); 2];
    assert_eq!(refused(&mut store, secret), not_found, "reserved channel");
    assert_eq!(refused(&mut store, old), not_found, "under the floor");
    let forbidden = vec![Err(ErrorCode::Forbidden); 2];
    assert_eq!(refused(&mut store, seen), forbidden, "message read");
}

#[test]
fn a_guest_cannot_tell_messages_apart_in_memory() {
    a_guest_cannot_tell_messages_apart(MemoryStore::default());
}

#[test]
fn a_guest_cannot_tell_messages_apart_in_sqlite() {
    a_guest_cannot_tell_messages_apart(sqlite());
}

#[test]
fn a_member_reads_before_his_role_counts_in_memory() {
    a_member_reads_before_his_role_counts(MemoryStore::default());
}

#[test]
fn a_member_reads_before_his_role_counts_in_sqlite() {
    a_member_reads_before_his_role_counts(sqlite());
}
