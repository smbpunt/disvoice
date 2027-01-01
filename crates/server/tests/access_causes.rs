//! Since when everyone reads each channel (F608), against a real server: each
//! cause of an access gained or lost, by someone who is absent when it happens.
//! What precedes the access is never readable « since arrival », nor ever
//! unread, in full either.

mod access_common;
mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use access_common::{Step, Visitor, agreed, read, texts, world};
use common::Client;
use common::roles::{EVERYONE, MEMBER, grant, new_role, role_id};
use common::settings::{Whom, allow, reset, set, set_in};
use disvoice_protocol::{
    BanDuration, BanSeconds, ChannelAction, ChannelId, ChannelName, ChannelType, ClientMessage,
    HistoryMode, Position, RoleRequest, SelfVoice, ServerMessage, SettingKey, SettingValue,
    SettingsScope, Status,
};
use last_seen_common::World;
use profile_common::is_voice_joined;
use role_common::{FIRST_CREATED, revoke, set_parent};

/// Bob is away while each of these steps opens, closes, then opens again
/// « salon » and « complet ».
async fn check(world: &mut World, bob: &Visitor, [gain, lose, regain]: [Step; 3]) {
    let places = ["salon", "complet"].map(|name| world.admin.channel(name));
    let [salon, complet] = places;
    let say = async |world: &mut World, text: &str| {
        for place in places {
            world.says(place, text).await;
        }
    };
    say(world, "un").await;
    assert_eq!(world.found(bob, salon).await, None);
    world.step(&gain).await;
    assert_eq!(world.found(bob, salon).await, read(&[], 0));
    assert_eq!(world.found(bob, complet).await, read(&["un"], 0));
    say(world, "deux").await;
    assert_eq!(world.found(bob, salon).await, read(&["deux"], 1));
    assert_eq!(world.found(bob, complet).await, read(&["un", "deux"], 1));
    world.step(&lose).await;
    assert_eq!(world.found(bob, salon).await, None);
    assert_eq!(world.found(bob, complet).await, None);
    say(world, "trois").await;
    world.step(&regain).await;
    say(world, "quatre").await;
    assert_eq!(world.found(bob, salon).await, read(&["quatre"], 1));
    let all = ["un", "deux", "trois", "quatre"];
    assert_eq!(world.found(bob, complet).await, read(&all, 1));
    assert_eq!(texts(&mut world.admin, salon).await, all);
}

#[tokio::test]
async fn a_role_given_then_taken_back() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let given = || Step::Ask(grant(bob.user_id, MEMBER));
    let taken = Step::Ask(revoke(bob.user_id, MEMBER));
    check(&mut world, &bob, [given(), taken, given()]).await;
    world.server.shutdown().await;
}

/// Bob, whose only role is the first one created.
async fn with_created_role(world: &mut World) -> Visitor {
    let bob = world.absent("absent").await;
    for request in new_role(FIRST_CREATED, &[]) {
        agreed(&mut world.admin, request).await;
    }
    agreed(&mut world.admin, grant(bob.user_id, FIRST_CREATED)).await;
    bob
}

#[tokio::test]
async fn the_parent_of_a_role_changed() {
    let mut world = world().await;
    let bob = with_created_role(&mut world).await;
    let under = |parent| Step::Ask(set_parent(role_id(FIRST_CREATED), role_id(parent)));
    let steps = [under(MEMBER), under(EVERYONE), under(MEMBER)];
    check(&mut world, &bob, steps).await;
    world.server.shutdown().await;
}

#[tokio::test]
async fn a_role_deleted() {
    let mut world = world().await;
    let bob = with_created_role(&mut world).await;
    let under = Step::Ask(set_parent(role_id(FIRST_CREATED), role_id(MEMBER)));
    let deleted = Step::Ask(ClientMessage::Roles(RoleRequest::DeleteRole {
        role_id: role_id(FIRST_CREATED),
        confirmed: None,
    }));
    let again = Step::Ask(grant(bob.user_id, MEMBER));
    check(&mut world, &bob, [under, deleted, again]).await;
    world.server.shutdown().await;
}

fn view(scope: SettingsScope, whom: Whom) -> Step {
    Step::Ask(set(scope, allow(ChannelAction::View, whom)))
}

#[tokio::test]
async fn the_list_of_the_server_changed() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let [open, close, again] = [Whom::Everyone, Whom::Members, Whom::Everyone];
    let steps = [open, close, again].map(|whom| view(SettingsScope::Server, whom));
    check(&mut world, &bob, steps).await;
    world.server.shutdown().await;
}

#[tokio::test]
async fn the_list_of_a_category_changed() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let category_id = world.category("Salons");
    let scope = SettingsScope::Category { category_id };
    let action = ChannelAction::View;
    let follows = Step::Ask(reset(scope, SettingKey::Allowed { action }));
    let steps = [
        view(scope, Whom::Everyone),
        follows,
        view(scope, Whom::Everyone),
    ];
    check(&mut world, &bob, steps).await;
    world.server.shutdown().await;
}

/// The list of a channel moves that channel alone.
#[tokio::test]
async fn the_list_of_a_channel_changed() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let [salon, complet] = ["salon", "complet"].map(|name| world.admin.channel(name));
    let list = |whom| Step::Ask(set_in(salon, allow(ChannelAction::View, whom)));
    world.says(salon, "un").await;
    world.step(&list(Whom::Everyone)).await;
    world.says(salon, "deux").await;
    assert_eq!(world.found(&bob, salon).await, read(&["deux"], 1));
    assert_eq!(world.found(&bob, complet).await, None);
    world.step(&list(Whom::Admins)).await;
    world.says(salon, "trois").await;
    assert_eq!(world.found(&bob, salon).await, None);
    world.step(&list(Whom::Everyone)).await;
    world.says(salon, "quatre").await;
    assert_eq!(world.found(&bob, salon).await, read(&["quatre"], 1));
    world.server.shutdown().await;
}

fn moved(world: &World, channel_id: ChannelId, category: &str) -> Step {
    Step::Ask(ClientMessage::MoveChannel {
        channel_id,
        category_id: Some(world.category(category)),
        position: Position(0),
        confirmed: None,
    })
}

#[tokio::test]
async fn a_channel_moved() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let salon = world.admin.channel("salon");
    let [open, closed] = ["Ouverts", "Fermés"].map(|name| moved(&world, salon, name));
    world.says(salon, "un").await;
    world.step(&open).await;
    world.says(salon, "deux").await;
    assert_eq!(world.found(&bob, salon).await, read(&["deux"], 1));
    world.step(&closed).await;
    world.says(salon, "trois").await;
    assert_eq!(world.found(&bob, salon).await, None);
    world.step(&open).await;
    world.says(salon, "quatre").await;
    assert_eq!(world.found(&bob, salon).await, read(&["quatre"], 1));
    world.server.shutdown().await;
}

/// The channels of a deleted category follow the server: one that was closed
/// opens for a member, one that was open closes for a visitor.
#[tokio::test]
async fn a_category_deleted() {
    let mut world = world().await;
    let (bob, carol) = (world.absent("absent").await, world.absent("autre").await);
    agreed(&mut world.admin, grant(bob.user_id, MEMBER)).await;
    let [open, closed] = ["ouvert", "fermé"].map(|name| world.admin.channel(name));
    let deleted = |world: &World, name| {
        Step::Ask(ClientMessage::DeleteCategory {
            category_id: world.category(name),
            confirmed: None,
        })
    };
    world.says(closed, "un").await;
    world.says(open, "un").await;
    assert_eq!(world.found(&bob, closed).await, None);
    let steps = ["Fermés", "Ouverts"].map(|name| deleted(&world, name));
    for step in steps {
        world.step(&step).await;
    }
    world.says(closed, "deux").await;
    world.says(open, "deux").await;
    assert_eq!(world.found(&bob, closed).await, read(&["deux"], 1));
    // Bob saw it before and after: nothing changed for him.
    assert_eq!(world.found(&bob, open).await, read(&["un", "deux"], 2));
    assert_eq!(world.found(&carol, open).await, None);
    agreed(&mut world.admin, grant(carol.user_id, MEMBER)).await;
    world.says(open, "trois").await;
    assert_eq!(world.found(&carol, open).await, read(&["trois"], 1));
    world.server.shutdown().await;
}

#[tokio::test]
async fn the_configuration_applied() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let members = "peuvent le rejoindre.\nview = [\"Membre\"]";
    let everyone = "peuvent le rejoindre.\nview = [\"Tout le monde\"]";
    let steps = [
        Step::File(members, everyone),
        Step::File(everyone, members),
        Step::File(members, everyone),
    ];
    check(&mut world, &bob, steps).await;
    world.server.shutdown().await;
}

/// Whoever arrives reads from there, and nothing said before is unread; the
/// role given on another day counts from that day.
#[tokio::test]
async fn a_first_connection() {
    let mut world = world().await;
    let [open, full] = ["ouvert", "ouvert et complet"].map(|name| world.admin.channel(name));
    for place in [open, full] {
        world.says(place, "un").await;
    }
    let bob = world.absent("absent").await;
    for place in [open, full] {
        world.says(place, "deux").await;
    }
    assert_eq!(world.found(&bob, open).await, read(&["deux"], 1));
    assert_eq!(world.found(&bob, full).await, read(&["un", "deux"], 1));
    world.server.shutdown().await;
}

/// A ban takes the access away: lifted, or once the person is back after its
/// end, they read from there. What was said between the end and the return is
/// not readable.
#[tokio::test]
async fn a_ban() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    agreed(&mut world.admin, grant(bob.user_id, MEMBER)).await;
    let salon = world.admin.channel("salon");
    let ban = |duration| ClientMessage::Ban {
        user_id: bob.user_id,
        duration,
    };
    world.says(salon, "un").await;
    assert_eq!(world.found(&bob, salon).await, read(&["un"], 1));
    world.does(ban(BanDuration::Permanent)).await;
    world.says(salon, "deux").await;
    let public_key = bob.client.identity.public_key();
    world.does(ClientMessage::Unban { public_key }).await;
    world.says(salon, "trois").await;
    assert_eq!(world.found(&bob, salon).await, read(&["trois"], 1));

    let seconds = BanSeconds::new(60).unwrap();
    world.does(ban(BanDuration::Temporary { seconds })).await;
    world.says(salon, "quatre").await;
    world.clock.advance_seconds(120);
    world.says(salon, "cinq").await;
    assert_eq!(world.found(&bob, salon).await, read(&[], 0));
    world.says(salon, "six").await;
    // Back already: the same access, from then on.
    assert_eq!(world.found(&bob, salon).await, read(&["six"], 1));
    world.says(salon, "sept").await;
    assert_eq!(world.found(&bob, salon).await, read(&["six", "sept"], 2));
    world.server.shutdown().await;
}

/// A channel created is read from its creation by whoever sees it, absent or
/// not, and by nobody else.
#[tokio::test]
async fn a_channel_created() {
    let mut world = world().await;
    let bob = world.absent("absent").await;
    let mut created = Vec::new();
    for (name, category) in [("neuf", "Ouverts"), ("caché", "Fermés")] {
        let create = ClientMessage::CreateChannel {
            category_id: Some(world.category(category)),
            name: ChannelName::new(name).unwrap(),
            channel_type: ChannelType::Text,
        };
        world.does(create).await;
        // Back, the admin knows the new channel.
        let twin = world.admin_client.twin();
        world.admin = world.enter(&twin, "admin", Status::Online).await;
        created.push(world.admin.channel(name));
    }
    for channel in &created {
        world.says(*channel, "un").await;
    }
    assert_eq!(world.found(&bob, created[0]).await, read(&["un"], 1));
    assert_eq!(world.found(&bob, created[1]).await, None);
    world.server.shutdown().await;
}

/// F54: a full history that becomes « since arrival » hides to each what
/// precedes their access, and gives it back when it is full again.
#[tokio::test]
async fn a_full_history_becomes_since_arrival() {
    let mut world = world().await;
    let full = world.admin.channel("ouvert et complet");
    let veteran = world.absent("absent").await;
    world.says(full, "un").await;
    let late = world.absent("autre").await;
    world.says(full, "deux").await;
    let all = ["un", "deux"];
    assert_eq!(world.found(&late, full).await, read(&all, 1));
    let mode = |history| set_in(full, SettingValue::History { history });
    agreed(&mut world.admin, mode(HistoryMode::SinceJoin)).await;
    assert_eq!(world.found(&late, full).await, read(&["deux"], 1));
    assert_eq!(world.found(&veteran, full).await, read(&all, 2));
    agreed(&mut world.admin, mode(HistoryMode::Full)).await;
    assert_eq!(world.found(&late, full).await, read(&all, 1));
    world.server.shutdown().await;
}

/// Another role, without losing the channel in between, changes nothing.
#[tokio::test]
async fn a_change_of_role_that_keeps_the_access() {
    let mut world = world().await;
    let bob = with_created_role(&mut world).await;
    let salon = world.admin.channel("salon");
    agreed(&mut world.admin, grant(bob.user_id, MEMBER)).await;
    world.says(salon, "un").await;
    let parent = set_parent(role_id(FIRST_CREATED), role_id(MEMBER));
    agreed(&mut world.admin, parent).await;
    world.does(revoke(bob.user_id, MEMBER)).await;
    world.says(salon, "deux").await;
    assert_eq!(world.found(&bob, salon).await, read(&["un", "deux"], 2));
    world.server.shutdown().await;
}

/// F110: moved into a voice channel that they do not see, someone has no access
/// to it; the day it opens to them, they read from there.
#[tokio::test]
async fn the_guest_of_a_voice_channel_has_no_access() {
    let mut world = world().await;
    let client = Client::new();
    let mut guest = world.enter(&client, "absent", Status::Online).await;
    let user_id = guest.user_id;
    let vocal = world.admin.channel("vocal");
    let open = ClientMessage::CreateChannel {
        category_id: Some(world.category("Ouverts")),
        name: ChannelName::new("hall").unwrap(),
        channel_type: ChannelType::Voice,
    };
    world.does(open).await;
    let layout = |m: &ServerMessage| matches!(m, ServerMessage::LayoutChanged { .. });
    let ServerMessage::LayoutChanged { channels, .. } = guest.wait_for(layout).await else {
        unreachable!()
    };
    let hall = channels.iter().find(|c| c.name.as_str() == "hall").unwrap();
    let join = ClientMessage::JoinVoice {
        channel_id: hall.id,
        self_voice: SelfVoice::Open,
    };
    guest.ask(join).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, user_id)).await;
    let channel_id = vocal;
    world
        .does(ClientMessage::MoveVoice {
            user_id,
            channel_id,
        })
        .await;
    world.says(vocal, "un").await;
    let fetch = ClientMessage::FetchHistory {
        channel_id: vocal,
        anchor: disvoice_protocol::HistoryAnchor::Latest,
    };
    let refused = guest.ask(fetch).await.0;
    assert_eq!(refused, Err(disvoice_protocol::ErrorCode::Forbidden));
    world.close(guest).await;
    agreed(&mut world.admin, grant(user_id, MEMBER)).await;
    world.says(vocal, "deux").await;
    let guest = Visitor { client, user_id };
    assert_eq!(world.found(&guest, vocal).await, read(&["deux"], 1));
    world.server.shutdown().await;
}
