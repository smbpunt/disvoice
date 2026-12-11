//! Channel and role filter (F92): full table.

use disvoice_protocol::{
    ChannelId, ChatMessage, Id, MessageBody, Nickname, Role, Timestamp, UserId,
};

use super::{Gate, Incoming, classify};

fn channel(id: u64) -> ChannelId {
    Id::new(id).unwrap()
}

fn user(id: u64) -> UserId {
    Id::new(id).unwrap()
}

fn message(channel_id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: Id::new(10).unwrap(),
        channel_id: channel(channel_id),
        author_id: user(author),
        author_nickname: Nickname::new("alice").unwrap(),
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new("supprime #jeux").unwrap(),
        ),
        created_at: Timestamp(0),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
    }
}

const BOT: u64 = 1;
const OURS: u64 = 5;

fn sort(channel_id: u64, gate: Gate, author: u64, role: Option<Role>) -> Incoming {
    classify(
        &message(channel_id, author),
        channel(OURS),
        gate,
        user(BOT),
        role,
    )
}

#[test]
fn only_admins_of_the_bot_channel_are_heard() {
    let admin = Some(Role::Admin);
    assert_eq!(
        sort(OURS, Gate::Ready, 2, admin),
        Incoming::FromAdmin("alice".into())
    );
    assert_eq!(
        sort(OURS, Gate::Ready, 2, Some(Role::Member)),
        Incoming::NotAdmin
    );
    assert_eq!(
        sort(OURS, Gate::Ready, 2, None),
        Incoming::NotAdmin,
        "unknown author"
    );
    assert_eq!(sort(OURS, Gate::Ready, BOT, admin), Incoming::FromBot);
}

/// The channel comes first: another channel is never read, even from an
/// admin; a non-reserved channel is not served.
#[test]
fn channel_is_checked_before_anything_else() {
    let admin = Some(Role::Admin);
    assert_eq!(sort(6, Gate::Ready, 2, admin), Incoming::OtherChannel);
    assert_eq!(sort(6, Gate::Ready, BOT, admin), Incoming::OtherChannel);
    for gate in [Gate::Waiting, Gate::NotReserved, Gate::Missing] {
        assert_eq!(
            sort(OURS, gate, 2, admin),
            Incoming::ChannelClosed,
            "{gate:?}"
        );
        assert_eq!(
            sort(OURS, gate, BOT, admin),
            Incoming::ChannelClosed,
            "{gate:?}"
        );
    }
}
