//! A role and a channel changed by one application, and first connections in
//! the middle of a change.

use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAction, ConfigText, DeletionPolicy, RoleIds, ServerName, ServerSnapshot, SettingValue,
    SettingsRequest, SettingsScope, Timestamp, VoiceLeaveReason,
};

use super::*;
use crate::moderation::AdminKeys;
use crate::rights::fixtures::{self, Rank, standings_told};

/// Everything `session` hears until the server takes this name, which `root`
/// gives it: the effects of what `root` asked before are then all told.
async fn heard(root: &mut Connection, session: &mut Connection, name: &str) -> Vec<ServerMessage> {
    let name = ServerName::new(name).unwrap();
    root.set_server_name(name.clone()).await.unwrap();
    let last = ServerMessage::ServerRenamed { name };
    let mut heard = Vec::new();
    loop {
        let message = hear(session, |_| true).await;
        if message == last {
            return heard;
        }
        heard.push(message);
    }
}

/// Channels of each full state received.
fn refreshed(messages: &[ServerMessage]) -> Vec<Vec<ChannelId>> {
    let seen = |server: &ServerSnapshot| server.channels.iter().map(|c| c.id).collect();
    let states = messages.iter().filter_map(|message| match message {
        ServerMessage::ViewRefreshed { server } => Some(seen(server)),
        _ => None,
    });
    states.collect()
}

/// `root` applies the configuration with these admins and these roles who see
/// the voice channel.
async fn apply(root: &mut Connection, admins: &[&Person], view: &str) {
    let text = ConfigText::new(configuration(admins, view)).unwrap();
    let base = root.get_config().await.unwrap().revision;
    let applied = root.apply_config(text, base, DeletionPolicy::Allow);
    applied.await.unwrap();
}

/// T265: one application reserves the voice channel and demotes someone
/// seated in it, then the reverse. No message ever shows them the channel
/// without being an admin, they leave it once, and they get one state.
#[tokio::test]
async fn a_role_and_a_channel_change_together() {
    let (root, bob) = (Person::new("root"), Person::new("bob"));
    let world = World::new(&[&root, &bob]).await;
    let mut chief = root.enter(&world.server).await;
    let mut session = bob.enter(&world.server).await;
    assert_eq!(ask(&mut session, closed::enter_voice()).await, Ok(()));

    apply(&mut chief, &[&root], "").await;
    let told = heard(&mut chief, &mut session, "un").await;
    let (chat, voice) = (channel(CHAT), channel(VOICE));
    let shows = |message: &ServerMessage| matches!(message, ServerMessage::LayoutChanged { channels, .. } if channels.iter().any(|c| c.id == voice));
    assert!(!told.iter().any(shows), "{told:?}");
    let demoted = standings_told(&[(me(&session).get(), Rank::Visitor)]);
    assert_eq!(told.iter().filter(|m| **m == demoted).count(), 1);
    let left = ServerMessage::VoiceLeft {
        user_id: me(&session),
        channel_id: voice,
        reason: VoiceLeaveReason::Restricted,
    };
    assert_eq!(told.iter().filter(|m| **m == left).count(), 1);
    assert_eq!(refreshed(&told), [vec![chat]]);
    let again = ask(&mut session, closed::enter_voice()).await;
    assert_eq!(again, Err(ErrorCode::NotFound));

    apply(&mut chief, &[&root, &bob], "\"Tout le monde\"").await;
    let told = heard(&mut chief, &mut session, "deux").await;
    assert_eq!(refreshed(&told), [vec![chat, voice]]);
    assert_eq!(ask(&mut session, closed::enter_voice()).await, Ok(()));
    world.server.shutdown().await;
}

/// T265: two first connections while their rights change: whoever becomes an
/// admin arrives as one, the other does not see the channel just reserved;
/// both are known everywhere at once.
#[tokio::test]
async fn a_first_connection_finds_the_rights_of_now() {
    let (root, alice, bob) = (
        Person::new("root"),
        Person::new("alice"),
        Person::new("bob"),
    );
    let world = World::new(&[&root]).await;
    let key = alice.key();
    let held = world.hold(move |db| {
        db.add_admin_key(&key, Timestamp(1)).unwrap();
        crate::layout::write(db, closed::reserve(VOICE));
    });
    let held = held.await;
    let (_, mut admin, mut member) = tokio::join!(
        held.release_after(2),
        alice.enter(&world.server),
        bob.enter(&world.server)
    );
    let seen = |session: &Connection| session.welcome().server.channels.len();
    assert_eq!((admin.welcome().role(), seen(&admin)), (Role::Admin, 2));
    assert_eq!((member.welcome().role(), seen(&member)), (Role::Member, 1));
    assert_eq!(ask(&mut admin, closed::enter_voice()).await, Ok(()));
    let refused = ask(&mut member, closed::enter_voice()).await;
    assert_eq!(refused, Err(ErrorCode::NotFound));
    say(&mut member, "bonjour").await;
    world.server.shutdown().await;
}

/// A change without effect is told like the others: whoever asked for it, and
/// the others, hear the result.
#[tokio::test]
async fn a_change_without_effect_is_told_once() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut chief = root.enter(&world.server).await;
    let mut session = Person::new("bob").enter(&world.server).await;
    let same = ClientMessage::Settings(SettingsRequest::SetSetting {
        scope: SettingsScope::Channel {
            channel_id: channel(VOICE),
        },
        value: SettingValue::Allowed {
            action: ChannelAction::View,
            roles: RoleIds::new(vec![fixtures::id(fixtures::EVERYONE)]).unwrap(),
        },
        confirmed: None,
    });
    assert_eq!(ask(&mut chief, same).await, Ok(()));
    let role = Role::Member;
    let user_id = me(&session);
    chief.set_role(user_id, role).await.unwrap();
    let told = heard(&mut chief, &mut session, "un").await;
    let layouts = |m: &&ServerMessage| matches!(m, ServerMessage::LayoutChanged { .. });
    assert_eq!(told.iter().filter(layouts).count(), 1);
    let changed = standings_told(&[(user_id.get(), Rank::Visitor)]);
    assert_eq!(told.iter().filter(|m| **m == changed).count(), 1);
    world.server.shutdown().await;
}
