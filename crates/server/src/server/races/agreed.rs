//! Two admins at once (F596, F609, F614): what one of them agreed to changes
//! while their request waits behind that of the other. Nothing is written, and
//! they are asked again with what it would do now.

use disvoice_protocol::{
    ChannelAction, Impact, ImpactId, ImpactKind, Retention, RoleId, RoleIds, RoleRequest,
    SettingValue, SettingsRequest, SettingsScope,
};

use super::ranks::{CREATED, give_new, grant};
use super::*;
use crate::rights::fixtures::{EVERYONE, MEMBER, id};

fn set(value: SettingValue) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::SetSetting {
        scope: SettingsScope::Server,
        value,
        confirmed: None,
    })
}

/// Who sees the channels that follow the server.
fn view(roles: &[u64]) -> ClientMessage {
    set(SettingValue::Allowed {
        action: ChannelAction::View,
        roles: RoleIds::new(roles.iter().copied().map(id).collect()).unwrap(),
    })
}

fn files(keep_files: Retention) -> ClientMessage {
    set(SettingValue::KeepFiles { keep_files })
}

fn delete(role: u64) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::DeleteRole {
        role_id: id(role),
        confirmed: None,
    })
}

fn agreeing(mut request: ClientMessage, impact: ImpactId) -> ClientMessage {
    match &mut request {
        ClientMessage::Settings(SettingsRequest::SetSetting { confirmed, .. })
        | ClientMessage::Roles(RoleRequest::DeleteRole { confirmed, .. }) => {
            *confirmed = Some(impact);
        }
        other => panic!("{other:?}"),
    }
    request
}

fn asked(answer: Result<(), ErrorCode>) -> Impact {
    match answer {
        Err(ErrorCode::ConfirmationRequired { impact }) => *impact,
        answer => panic!("{answer:?}"),
    }
}

/// `first` then `second`, each of an admin who agreed to what it did when
/// nothing had changed, wait together; what the second is asked again, and
/// that it goes through with that.
async fn race(world: &World, admins: &mut [Connection; 2], requests: [ClientMessage; 2]) -> Impact {
    let [first, second] = admins;
    let [one, two] = requests;
    let shown = asked(ask(first, one.clone()).await);
    let old = asked(ask(second, two.clone()).await);
    let held = world.hold(|_| ()).await;
    let one = first.send(agreeing(one, shown.id)).await.unwrap();
    held.reached(1).await;
    let late = second.send(agreeing(two.clone(), old.id)).await.unwrap();
    held.release_after(2).await;
    assert_eq!(answer(first, one).await, Ok(()));
    let again = asked(answer(second, late).await);
    assert_ne!(again.id, old.id);
    let agreed = ask(second, agreeing(two, again.id)).await;
    assert_eq!(agreed, Ok(()));
    again
}

async fn two_admins() -> (World, [Connection; 2]) {
    let (root, other) = (Person::new("root"), Person::new("other"));
    let world = World::new(&[&root, &other]).await;
    let admins = [
        root.enter(&world.server).await,
        other.enter(&world.server).await,
    ];
    (world, admins)
}

/// F609: one opens the server to the members, the other to everyone: the second
/// one is told that the members see it already.
#[tokio::test]
async fn of_two_openings_the_second_is_asked_again() {
    let (world, mut admins) = two_admins().await;
    assert_eq!(ask(&mut admins[0], view(&[])).await, Ok(()));
    let again = race(&world, &mut admins, [view(&[MEMBER]), view(&[EVERYONE])]).await;
    let ImpactKind::Channels { opened, .. } = again.kind else {
        panic!("{again:?}");
    };
    let [change] = opened.channels.as_slice() else {
        panic!("{opened:?}");
    };
    assert_eq!(change.channel_id, channel(CHAT));
    assert_eq!(change.before.as_slice(), [id(MEMBER)]);
    let after = [MEMBER, EVERYONE].map(id);
    assert_eq!(change.after.as_slice(), after);
    world.server.shutdown().await;
}

/// F614: one keeps the files a month, the other a week: the second one is told
/// from how long now.
#[tokio::test]
async fn of_two_shorter_durations_the_second_is_asked_again() {
    let (world, mut admins) = two_admins().await;
    let requests = [files(Retention::Days30), files(Retention::Days7)];
    let again = race(&world, &mut admins, requests).await;
    let ImpactKind::Channels { shortened, .. } = again.kind else {
        panic!("{again:?}");
    };
    let changes = shortened.channels.as_slice().iter();
    let durations = changes.map(|change| (change.before.keep_files, change.after.keep_files));
    let expected = (Retention::Days30, Retention::Days7);
    assert_eq!(durations.collect::<Vec<_>>(), [expected; 2]);
    world.server.shutdown().await;
}

/// F596: a role given to someone else while another admin deletes it: how many
/// lose it has changed, and it is still there.
#[tokio::test]
async fn a_role_given_while_it_is_deleted_is_asked_again() {
    let (world, [mut first, mut second]) = two_admins().await;
    let alice = Person::new("alice").enter(&world.server).await;
    let bob = Person::new("bob").enter(&world.server).await;
    give_new(&mut first, CREATED, Some(me(&alice)), &[]).await;
    assert_eq!(ask(&mut first, view(&[CREATED])).await, Ok(()));
    let holders = |impact: &Impact| match &impact.kind {
        ImpactKind::RoleDeleted { holders, .. } => holders.get(),
        other @ (ImpactKind::Channels { .. } | ImpactKind::Unknown) => panic!("{other:?}"),
    };
    let old = asked(ask(&mut second, delete(CREATED)).await);
    assert_eq!(holders(&old), 1);

    let held = world.hold(|_| ()).await;
    let given = first.send(grant(me(&bob), CREATED)).await.unwrap();
    held.reached(1).await;
    let deleted = agreeing(delete(CREATED), old.id);
    let deleted = second.send(deleted).await.unwrap();
    held.release_after(2).await;
    assert_eq!(answer(&mut first, given).await, Ok(()));
    let again = asked(answer(&mut second, deleted).await);
    assert_eq!(holders(&again), 2);
    let role: RoleId = id(CREATED);
    let roles = world
        .server
        .database
        .call(|db| crate::roles::RolesReader::roles_now(db).unwrap());
    assert!(roles.await.unwrap().holds(me(&bob), role));
    let agreed = agreeing(delete(CREATED), again.id);
    assert_eq!(ask(&mut second, agreed).await, Ok(()));
    world.server.shutdown().await;
}
