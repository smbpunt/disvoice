//! Since when a channel is read (F608), for what arrives behind the change
//! that gives the access or takes it back: the rights and the dates change
//! together, and what waits is judged with both.

use disvoice_protocol::{
    ChannelAction, ConfigRequest, ConfigText, DeletionPolicy, Emoji, HistoryMode, OutgoingContent,
    RoleIds, SettingValue, SettingsRequest, SettingsScope, Timestamp,
};

use super::*;
use crate::clock::ManualClock;
use crate::moderation::AdminKeys;

/// The text channel, seen by the admins only and read since arrival, with a
/// message of `root`.
async fn closed(world: &World, root: &Person) -> (Connection, MessageId) {
    let mut session = root.enter(&world.server).await;
    let action = ChannelAction::View;
    let roles = RoleIds::new(Vec::new()).unwrap();
    let history = HistoryMode::SinceJoin;
    let values = [
        SettingValue::Allowed { action, roles },
        SettingValue::History { history },
    ];
    for value in values {
        let request = ClientMessage::Settings(SettingsRequest::SetSetting {
            scope: SettingsScope::Channel {
                channel_id: channel(CHAT),
            },
            value,
            confirmed: None,
        });
        assert_eq!(ask(&mut session, request).await, Ok(()));
    }
    let old = say(&mut session, "ancien").await;
    (session, old)
}

fn react(message_id: MessageId) -> ClientMessage {
    ClientMessage::AddReaction {
        message_id,
        emoji: Emoji::new("👍").unwrap(),
    }
}

fn page() -> ClientMessage {
    ClientMessage::FetchHistory {
        channel_id: channel(CHAT),
        anchor: disvoice_protocol::HistoryAnchor::Latest,
    }
}

/// Messages of the page asked by this request, sent right after its `ack`.
async fn shown(connection: &mut Connection, asked: RequestId) -> Vec<MessageId> {
    assert_eq!(answer(connection, asked).await, Ok(()));
    let is_page = |m: &ServerMessage| matches!(m, ServerMessage::History(_));
    match hear(connection, is_page).await {
        ServerMessage::History(page) => page.messages.iter().map(|m| m.id).collect(),
        other => unreachable!("{other:?}"),
    }
}

/// The next message that `connection` hears is this one.
async fn hears(connection: &mut Connection, expected: MessageId) {
    let created = |m: &ServerMessage| matches!(m, ServerMessage::MessageCreated { .. });
    match hear(connection, created).await {
        ServerMessage::MessageCreated { message } => assert_eq!(message.id, expected),
        other => unreachable!("{other:?}"),
    }
}

/// Bob and carol, who will gain or lose the access together: a session sends
/// one request at a time, each waits with its own.
fn two() -> [Person; 2] {
    [Person::new("bob"), Person::new("carol")]
}

/// Gives the access, or takes it back.
fn admins(keys: [PublicKey; 2], given: bool) -> impl FnOnce(&mut SqliteStore) + Send + 'static {
    move |db| {
        for key in &keys {
            if given {
                db.add_admin_key(key, Timestamp(0)).unwrap();
            } else {
                db.remove_admin_key(key).unwrap();
            }
        }
    }
}

/// A page and a reaction asked behind the change that gives the access: the
/// page is accepted, without anything of what precedes it.
#[tokio::test]
async fn what_waits_behind_an_access_given_reads_from_there() {
    let (root, people) = (Person::new("root"), two());
    let world = World::new(&[&root]).await;
    let (mut chief, old) = closed(&world, &root).await;
    let mut bob = people[0].enter(&world.server).await;
    let mut carol = people[1].enter(&world.server).await;
    assert_eq!(ask(&mut bob, page()).await, Err(ErrorCode::NotFound));
    let keys = people.each_ref().map(Person::key);
    let held = world.hold(admins(keys, true)).await;
    let asked = bob.send(page()).await.unwrap();
    let reaction = carol.send(react(old)).await.unwrap();
    held.release_after(2).await;
    assert!(shown(&mut bob, asked).await.is_empty());
    let refused = answer(&mut carol, reaction).await;
    assert_eq!(refused, Err(ErrorCode::NotFound));
    let new = say(&mut chief, "nouveau").await;
    for session in [&mut bob, &mut carol] {
        hears(session, new).await;
        let asked = session.send(page()).await.unwrap();
        assert_eq!(shown(session, asked).await, [new]);
    }
    world.server.shutdown().await;
}

/// The access taken back while the same requests wait: refused; given again,
/// what was readable no longer is.
#[tokio::test]
async fn what_waits_behind_an_access_taken_back_is_refused() {
    let (root, people) = (Person::new("root"), two());
    let world = World::new(&[&root, &people[0], &people[1]]).await;
    let mut bob = people[0].enter(&world.server).await;
    let mut carol = people[1].enter(&world.server).await;
    let (_chief, old) = closed(&world, &root).await;
    let asked = bob.send(page()).await.unwrap();
    assert_eq!(shown(&mut bob, asked).await, [old]);
    let keys = people.each_ref().map(Person::key);
    let held = world.hold(admins(keys, false)).await;
    let asked = bob.send(page()).await.unwrap();
    let reaction = carol.send(react(old)).await.unwrap();
    held.release_after(2).await;
    assert_eq!(answer(&mut bob, asked).await, Err(ErrorCode::NotFound));
    let refused = answer(&mut carol, reaction).await;
    assert_eq!(refused, Err(ErrorCode::NotFound));
    let again = admins(people.each_ref().map(Person::key), true);
    world.server.database.call(again).await.unwrap();
    let asked = bob.send(page()).await.unwrap();
    assert!(shown(&mut bob, asked).await.is_empty());
    world.server.shutdown().await;
}

/// A message written just before the access is given and one written just
/// after: the second only is heard, and read.
#[tokio::test]
async fn a_message_sent_around_an_access_given() {
    let (root, other, people) = (Person::new("root"), Person::new("other"), two());
    let world = World::new(&[&root, &other]).await;
    let mut second = other.enter(&world.server).await;
    let (mut first, _) = closed(&world, &root).await;
    let mut bob = people[0].enter(&world.server).await;
    let held = world.hold(|_| ()).await;
    let text = |text: &str| ClientMessage::SendMessage {
        channel_id: channel(CHAT),
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    };
    first.send(text("avant")).await.unwrap();
    held.reached(1).await;
    let database = world.server.database.clone();
    let give = admins(people.each_ref().map(Person::key), true);
    let given = tokio::spawn(async move { database.call(give).await.unwrap() });
    held.reached(2).await;
    second.send(text("après")).await.unwrap();
    held.release_after(3).await;
    given.await.unwrap();
    let author = me(&second);
    let after = |m: &ServerMessage| matches!(m, ServerMessage::MessageCreated { message } if message.author_id == author);
    let ServerMessage::MessageCreated { message } = hear(&mut second, after).await else {
        unreachable!()
    };
    hears(&mut bob, message.id).await;
    let asked = bob.send(page()).await.unwrap();
    assert_eq!(shown(&mut bob, asked).await, [message.id]);
    world.server.shutdown().await;
}

/// A ban of the configuration that is over by the time it is announced took the
/// access away all the same: the person is disconnected, and reads from their
/// return.
#[tokio::test]
async fn a_ban_over_before_it_is_announced() {
    let (root, bob) = (Person::new("root"), Person::new("bob"));
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
    let world = World::at(&[&root], Arc::<ManualClock>::clone(&clock)).await;
    let mut chief = root.enter(&world.server).await;
    let mut session = bob.enter(&world.server).await;
    say(&mut chief, "ancien").await;
    let config = chief.get_config().await.unwrap();
    // Ten seconds after the clock.
    let ban = format!(
        "\n[[bans]]\npublic_key = \"{}\"\nexpires = 2023-11-14T22:13:30Z\n",
        bob.key().to_hex()
    );
    let apply = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(config.toml.into_inner() + &ban).unwrap(),
        base_revision: config.revision,
        deletions: DeletionPolicy::Refuse,
    });
    let held = world.hold(|_| ()).await;
    let asked = chief.send(apply).await.unwrap();
    held.reached(1).await;
    clock.advance_seconds(20);
    held.release_after(1).await;
    assert_eq!(answer(&mut chief, asked).await, Ok(()));
    let banned = |m: &ServerMessage| matches!(m, ServerMessage::Disconnected { .. });
    hear(&mut session, banned).await;
    let mut session = bob.enter(&world.server).await;
    let new = say(&mut chief, "nouveau").await;
    hears(&mut session, new).await;
    world.server.shutdown().await;
}
