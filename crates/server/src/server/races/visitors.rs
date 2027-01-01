//! Who sees the members, and who is shown to everyone, changed while a request
//! waits behind the change (F602, F603): judged on what is written, and told
//! the same way.

use disvoice_protocol::{
    DirectEvent, DirectRequest, Emoji, OutgoingContent, ProfileRequest, Timestamp,
};

use super::*;
use crate::moderation::AdminKeys;

fn card(user_id: UserId) -> ClientMessage {
    ClientMessage::Profile(ProfileRequest::FetchProfile { user_id })
}

fn write(channel_id: ChannelId) -> ClientMessage {
    ClientMessage::SendMessage {
        channel_id,
        content: OutgoingContent::text(MessageBody::new("bonjour").unwrap()),
        reply_to: None,
    }
}

/// What writes in the conversation `place`, whose message is `message_id`, and
/// what opens another with `user_id`.
fn writing(place: ChannelId, message_id: MessageId, user_id: UserId) -> [ClientMessage; 5] {
    let body = Some(MessageBody::new("autre").unwrap());
    [
        write(place),
        ClientMessage::AddReaction {
            message_id,
            emoji: Emoji::new("👍").unwrap(),
        },
        ClientMessage::EditMessage {
            message_id,
            body,
            remove_attachments: Default::default(),
        },
        ClientMessage::PinMessage { message_id },
        ClientMessage::Direct(DirectRequest::OpenDirect { user_id }),
    ]
}

/// The conversation of `session` with this member, and a message there.
async fn conversation(session: &mut Connection, user_id: UserId) -> (ChannelId, MessageId) {
    let open = ClientMessage::Direct(DirectRequest::OpenDirect { user_id });
    let asked = session.send(open).await.unwrap();
    answer(session, asked).await.unwrap();
    let opened = hear(session, |m| {
        matches!(m, ServerMessage::Direct(DirectEvent::Conversation { .. }))
    });
    let ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) = opened.await else {
        unreachable!()
    };
    let place = conversation.parts().channel_id;
    session.send(write(place)).await.unwrap();
    let written = hear(session, |m| {
        matches!(m, ServerMessage::MessageCreated { .. })
    });
    let ServerMessage::MessageCreated { message } = written.await else {
        unreachable!()
    };
    (place, message.id)
}

/// Sends this request behind `write`; what it is answered.
async fn behind(
    world: &World,
    session: &mut Connection,
    (request, write): (
        ClientMessage,
        impl FnOnce(&mut SqliteStore) + Send + 'static,
    ),
) -> Result<(), ErrorCode> {
    let held = world.hold(write).await;
    let asked = session.send(request).await.unwrap();
    held.release_after(1).await;
    answer(session, asked).await
}

/// F603: the right lost while a message waits; then given back while another
/// one waits.
#[tokio::test]
async fn a_member_who_stops_seeing_the_others_writes_to_nobody() {
    let (root, chief) = (Person::new("root"), Person::new("chief"));
    let world = World::new(&[&root, &chief]).await;
    let _watching = root.enter(&world.server).await;
    let bob = Person::new("bob").enter(&world.server).await;
    let mut session = chief.enter(&world.server).await;
    let (place, message) = conversation(&mut session, me(&bob)).await;
    let key = chief.key();
    for request in writing(place, message, me(&bob)) {
        let lost = move |db: &mut SqliteStore| {
            db.remove_admin_key(&key).unwrap();
        };
        let refused = behind(&world, &mut session, (request.clone(), lost)).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden), "{request:?}");
        let given = move |db: &mut SqliteStore| {
            db.add_admin_key(&key, Timestamp(1)).unwrap();
        };
        let done = behind(&world, &mut session, (request.clone(), given)).await;
        assert_eq!(done, Ok(()), "{request:?}");
    }
    world.server.shutdown().await;
}

/// F602: an admin demoted while a visitor asks for their card, or blocks them:
/// a stranger by then, like somebody who does not exist.
#[tokio::test]
async fn a_former_admin_is_a_stranger_to_what_waits() {
    let (root, chief) = (Person::new("root"), Person::new("chief"));
    let world = World::new(&[&root, &chief]).await;
    let _watching = root.enter(&world.server).await;
    let demoted = chief.enter(&world.server).await;
    let mut visitor = Person::new("visitor").enter(&world.server).await;
    let user_id = me(&demoted);
    assert_eq!(ask(&mut visitor, card(user_id)).await, Ok(()));
    let key = chief.key();
    let held = world.hold(move |db| db.remove_admin_key(&key).unwrap());
    let held = held.await;
    let asked = visitor.send(card(user_id)).await.unwrap();
    held.release_after(1).await;
    assert_eq!(answer(&mut visitor, asked).await, Err(ErrorCode::NotFound));
    let block = ClientMessage::Direct(DirectRequest::BlockUser { user_id });
    assert_eq!(ask(&mut visitor, block).await, Err(ErrorCode::NotFound));
    world.server.shutdown().await;
}

/// The twin: named while the request waits, they are known.
#[tokio::test]
async fn a_new_admin_is_known_to_what_waits() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let _watching = root.enter(&world.server).await;
    let alice = Person::new("alice");
    let named = alice.enter(&world.server).await;
    let mut visitor = Person::new("visitor").enter(&world.server).await;
    let user_id = me(&named);
    let unknown = ask(&mut visitor, card(user_id)).await;
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    let key = alice.key();
    let given = move |db: &mut SqliteStore| {
        db.add_admin_key(&key, Timestamp(1)).unwrap();
    };
    let known = behind(&world, &mut visitor, (card(user_id), given)).await;
    assert_eq!(known, Ok(()));
    world.server.shutdown().await;
}
