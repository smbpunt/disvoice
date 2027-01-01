//! What is asked before a change that opens channels, keeps them for less time
//! or deletes a role (F596, F609, F614), against a real server: nothing is
//! written nor erased before the agreement, and what left is erased after it.

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use std::time::Duration;

use common::roles::{ADMIN, EVERYONE, MEMBER, grant, new_role, role_id};
use common::settings::{Whom, agreeing, allow, allow_roles, reset, reset_all, set, set_in};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    CategoryId, ChannelAction, ChannelId, CleanupCount, ClientMessage, ErrorCode, Impact,
    ImpactKind, Position, Retention, RoleIds, RoleRequest, ServerMessage, ServerRight, SettingKey,
    SettingValue, SettingsScope, Status, ViewChange,
};
use files_common::Session;
use last_seen_common::World;
use role_common::{FIRST_CREATED, set_parent};
use storage_common::{DAY, START, messages_of, messages_until, post, start_server_at};

/// A world that erases only when a change asks for it: no pass of its own.
async fn world(channels: &str) -> World {
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, channels);
    let data = tempfile::tempdir().unwrap();
    let (server, clock) = start_server_at(config, data.path(), START, Duration::ZERO).await;
    let admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    World {
        server,
        data,
        clock,
        admin,
        admin_client,
    }
}

/// A category with these text channels.
fn category(name: &str, channels: &[&str]) -> String {
    let channels = channels
        .iter()
        .map(|channel| format!("[[categories.channels]]\nname = \"{channel}\"\ntype = \"text\"\n"));
    let channels: String = channels.collect();
    format!("[[categories]]\nname = \"{name}\"\n{channels}")
}

fn category_of(session: &Session, name: &str) -> CategoryId {
    let mut all = session.server.categories.iter();
    all.find(|found| found.name.as_str() == name).unwrap().id
}

fn messages(keep_messages: Retention) -> SettingValue {
    SettingValue::KeepMessages { keep_messages }
}

fn move_to(channel_id: ChannelId, category_id: Option<CategoryId>) -> ClientMessage {
    ClientMessage::MoveChannel {
        channel_id,
        category_id,
        position: Position(0),
        confirmed: None,
    }
}

fn delete_category(category_id: CategoryId) -> ClientMessage {
    ClientMessage::DeleteCategory {
        category_id,
        confirmed: None,
    }
}

/// What the server asks to agree to, without agreeing.
async fn asked(session: &mut Session, request: ClientMessage) -> Impact {
    match session.ask(request.clone()).await.0 {
        Err(ErrorCode::ConfirmationRequired { impact }) => *impact,
        answer => panic!("{request:?}: {answer:?}"),
    }
}

/// Channels kept for less time, and what would leave them.
fn shortened(impact: &Impact) -> (Vec<ChannelId>, CleanupCount) {
    let ImpactKind::Channels {
        shortened, leaving, ..
    } = &impact.kind
    else {
        panic!("{impact:?}");
    };
    let channels = shortened.channels.as_slice().iter();
    (channels.map(|change| change.channel_id).collect(), *leaving)
}

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// F614: a category kept for less time: what leaves every channel that follows
/// it is added up, without the one that has its own duration nor those of
/// elsewhere; nothing leaves before the agreement, which a new message does not
/// make stale.
#[tokio::test]
async fn what_leaves_the_channels_that_follow_is_added_up() {
    let channels = format!(
        "[[channels]]\nname = \"ailleurs\"\ntype = \"text\"\n{}keep_messages = 365\n",
        category("Archives", &["un", "deux", "propre"])
    );
    let mut world = world(&channels).await;
    let address = world.server.local_addr();
    let admin = &mut world.admin;
    let [away, one, two, own] = ["ailleurs", "un", "deux", "propre"].map(|n| admin.channel(n));
    for (channel, texts) in [(away, 1), (one, 2), (two, 1), (own, 3)] {
        for _ in 0..texts {
            post(admin, address, channel, Some("vieux"), &[]).await;
        }
    }
    post(admin, address, two, Some("avec"), &[b"abc"]).await;
    world.clock.advance_seconds(30 * DAY);
    let scope = SettingsScope::Category {
        category_id: category_of(admin, "Archives"),
    };
    let week = set(scope, messages(Retention::Days7));
    let impact = asked(admin, week.clone()).await;
    assert_eq!(shortened(&impact), (vec![one, two], count(4, 1, 3)));
    for (channel, left) in [(one, 2), (two, 2), (own, 3)] {
        assert_eq!(messages_of(admin, channel).await, left, "before agreeing");
    }
    // The count changes, and what is agreed to does not.
    post(admin, address, one, Some("récent"), &[]).await;
    assert_eq!(asked(admin, week.clone()).await.id, impact.id);
    admin.ask(agreeing(week, impact.id)).await.0.unwrap();
    messages_until(admin, one, 1).await;
    messages_until(admin, two, 0).await;
    assert_eq!(messages_of(admin, own).await, 3);
    assert_eq!(messages_of(admin, away).await, 1);
    world.server.shutdown().await;
}

/// F614, X211: moved into a category kept for less time, taken out of one that
/// keeps longer, left by it, or its value given back, alone or with the others:
/// each is asked first, erases nothing meanwhile, then erases at once. Whoever
/// only manages the channels is asked too, and told no role.
#[tokio::test]
async fn whatever_shortens_is_asked_then_erases() {
    let long = ["Sortie", "Supprimée", "Rendue", "Tout rendu"];
    let inside = ["sorti", "orphelin", "rendu", "tout"];
    let mut channels = category("Courte", &["témoin"]);
    for (name, channel) in long.iter().zip(inside) {
        channels += &category(name, &[channel]);
    }
    let mut world = world(&channels).await;
    let address = world.server.local_addr();
    let mut manager = world
        .holder(FIRST_CREATED, &[ServerRight::ManageChannels])
        .await;
    let admin = &mut world.admin;
    let of = |category_id| SettingsScope::Category { category_id };
    let [out, deleted, back, all_back] = long.map(|name| category_of(admin, name));
    let short = category_of(admin, "Courte");
    for category in [out, deleted, back, all_back] {
        let forever = set(of(category), messages(Retention::Forever));
        admin.ask(forever).await.0.unwrap();
    }
    let month = set(SettingsScope::Server, messages(Retention::Days30));
    admin.agree(month).await;
    admin
        .agree(set(of(short), messages(Retention::Days7)))
        .await;
    let moved = admin.channel("sorti");
    let cases = [
        (moved, move_to(moved, None)),
        (admin.channel("orphelin"), delete_category(deleted)),
        (
            admin.channel("rendu"),
            reset(of(back), SettingKey::KeepMessages),
        ),
        (admin.channel("tout"), reset_all(of(all_back))),
    ];
    for (channel, _) in &cases {
        post(admin, address, *channel, Some("vieux"), &[]).await;
    }
    world.clock.advance_seconds(40 * DAY);
    for (rank, (channel, request)) in cases.into_iter().enumerate() {
        // The first two are for whoever manages the channels.
        let asks = if rank < 2 { &mut manager } else { &mut *admin };
        let impact = asked(asks, request.clone()).await;
        assert_eq!(shortened(&impact), (vec![channel], count(1, 0, 0)));
        let told = serde_json::to_string(&impact).unwrap();
        assert!(!told.contains("role"), "{told}");
        assert_eq!(messages_of(admin, channel).await, 1);
        let asks = if rank < 2 { &mut manager } else { &mut *admin };
        let agreed = asks.ask(agreeing(request, impact.id)).await.0;
        assert_eq!(agreed, Ok(()));
        messages_until(admin, channel, 0).await;
    }
    // From a month to a week.
    post(admin, address, moved, Some("dix jours"), &[]).await;
    world.clock.advance_seconds(10 * DAY);
    let impact = manager.agree(move_to(moved, Some(short))).await;
    assert_eq!(shortened(&impact).0, [moved]);
    messages_until(&mut world.admin, moved, 0).await;
    world.server.shutdown().await;
}

/// Channel, then the roles that see it before and after.
type Seen = (ChannelId, Vec<u64>, Vec<u64>);

fn seen(change: &ViewChange) -> Seen {
    let ids = |roles: &RoleIds| roles.as_slice().iter().map(|role| role.get()).collect();
    (change.channel_id, ids(&change.before), ids(&change.after))
}

fn opened(impact: &Impact) -> Vec<Seen> {
    let ImpactKind::Channels { opened, .. } = &impact.kind else {
        panic!("{impact:?}");
    };
    opened.channels.as_slice().iter().map(seen).collect()
}

const ROOMS: &str = "[[channels]]\nname = \"ouvert\"\ntype = \"text\"\n\
     [[channels]]\nname = \"fermé\"\ntype = \"text\"\nview = []\n\
     [[channels]]\nname = \"partagé\"\ntype = \"text\"\nview = []\n\
     [[channels]]\nname = \"vide\"\ntype = \"text\"\nview = []\n";

const RAID: u64 = FIRST_CREATED;
const CHILD: u64 = RAID + 1;
const LONELY: u64 = RAID + 2;

/// Raid sees « fermé », « partagé » is for it and the members, « vide » for a
/// role that nobody has.
async fn rooms() -> World {
    let mut world = world(ROOMS).await;
    for role in [RAID, CHILD, LONELY] {
        for request in new_role(role, &[]) {
            world.does(request).await;
        }
    }
    let lists: [(&str, &[u64]); 3] = [
        ("fermé", &[RAID]),
        ("partagé", &[RAID, MEMBER]),
        ("vide", &[LONELY]),
    ];
    for (name, roles) in lists {
        let channel = world.admin.channel(name);
        let list = allow_roles(ChannelAction::View, roles);
        // The roles of one channel are on the screen of whoever chooses them.
        world.does(set_in(channel, list)).await;
    }
    world
}

/// F609: another parent gives the role, and those who have it, what the parent
/// sees: asked first, whether anybody has it or not. The server opened to all
/// is asked too, and a list that closes is not.
#[tokio::test]
async fn a_parent_that_opens_channels_is_asked_first() {
    let mut world = rooms().await;
    let mut session = world.enter(&Client::new(), "alice", Status::Online).await;
    let admin = &mut world.admin;
    let [open, closed, shared] = ["ouvert", "fermé", "partagé"].map(|n| admin.channel(n));
    admin.ask(grant(session.user_id, CHILD)).await.0.unwrap();
    let under = set_parent(role_id(CHILD), role_id(RAID));
    let impact = admin.agree(under).await;
    assert_eq!(
        opened(&impact),
        [
            (closed, vec![RAID], vec![RAID, CHILD]),
            (shared, vec![MEMBER, RAID], vec![MEMBER, RAID, CHILD]),
        ]
    );
    let shows = |message: &ServerMessage| match message {
        ServerMessage::ViewRefreshed { server } => server.channels.iter().any(|c| c.id == closed),
        _ => false,
    };
    session.wait_for(shows).await;
    // Given back to everybody: it opens nothing.
    world
        .does(set_parent(role_id(CHILD), role_id(EVERYONE)))
        .await;
    let view = |whom| set(SettingsScope::Server, allow(ChannelAction::View, whom));
    world.does(view(Whom::Admins)).await;
    let impact = world.admin.agree(view(Whom::Members)).await;
    assert_eq!(opened(&impact), [(open, vec![], vec![MEMBER])]);
    world.server.shutdown().await;
}

/// F596: what deleting a role closes, for its holders as for those of its
/// children, with how many lose it. Nothing is asked where nobody loses a
/// channel: that of a role nobody has, or that another role still shows.
#[tokio::test]
async fn a_deleted_role_says_what_it_closes() {
    let mut world = rooms().await;
    let under = set_parent(role_id(CHILD), role_id(RAID));
    world.admin.agree(under).await;
    let mut sessions = Vec::new();
    for (name, roles) in [
        ("raid", &[RAID][..]),
        ("les deux", &[RAID, MEMBER]),
        ("enfant", &[CHILD]),
    ] {
        let session = world.enter(&Client::new(), name, Status::Online).await;
        for role in roles {
            world.does(grant(session.user_id, *role)).await;
        }
        sessions.push(session);
    }
    let delete = |role| {
        ClientMessage::Roles(RoleRequest::DeleteRole {
            role_id: role_id(role),
            confirmed: None,
        })
    };
    let [closed, shared] = ["fermé", "partagé"].map(|n| world.admin.channel(n));
    // Nobody has it, whatever it is alone to show.
    world.does(delete(LONELY)).await;
    // Only a role of its own channels, as the admins are told.
    let impact = asked(&mut world.admin, delete(RAID)).await;
    let ImpactKind::RoleDeleted {
        role_id: deleted,
        holders,
        closed: closes,
    } = &impact.kind
    else {
        panic!("{impact:?}");
    };
    assert_eq!((*deleted, holders.get()), (role_id(RAID), 2));
    let found: Vec<Seen> = closes.channels.as_slice().iter().map(seen).collect();
    let expected = [
        (closed, vec![RAID, CHILD], vec![]),
        (shared, vec![MEMBER, RAID, CHILD], vec![MEMBER]),
    ];
    assert_eq!((found.as_slice(), closes.total), (&expected[..], 2));
    // Still there, and still seen.
    let text = sessions[0].send(closed, Some("encore là"), &[]).await;
    assert!(text.is_ok());
    let agreed = agreeing(delete(RAID), impact.id);
    world.does(agreed).await;
    let text = sessions[0].send(closed, Some("trop tard"), &[]).await;
    assert_eq!(text.map(|_| ()), Err(ErrorCode::NotFound));
    assert!(sessions[1].send(shared, Some("ici"), &[]).await.is_ok());
    // The child of nobody now: it shows nothing that everyone does not see.
    world.does(delete(CHILD)).await;
    let admins = delete(ADMIN);
    let refused = world.admin.ask(admins).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidState));
    world.server.shutdown().await;
}

/// F599, F609: whoever manages the channels sends the agreement that an admin
/// was asked for: refused as without it, and told no role.
#[tokio::test]
async fn the_agreement_of_a_manager_opens_nothing() {
    let channels = format!(
        "{}view = [\"Membre\"]\n{}",
        category("Ouverte", &["libre"]),
        category("Gérants", &["bureau"]),
    );
    let mut world = world(&channels).await;
    let mut manager = world
        .holder(FIRST_CREATED, &[ServerRight::ManageChannels])
        .await;
    world.does(grant(manager.user_id, MEMBER)).await;
    let admin = &mut world.admin;
    let (office, open) = (admin.channel("bureau"), category_of(admin, "Ouverte"));
    let offices = category_of(admin, "Gérants");
    let scope = SettingsScope::Category {
        category_id: offices,
    };
    let managers = allow_roles(ChannelAction::View, &[FIRST_CREATED]);
    admin.ask(set(scope, managers)).await.0.unwrap();
    for request in [
        move_to(office, Some(open)),
        move_to(office, None),
        delete_category(offices),
    ] {
        let impact = asked(admin, request.clone()).await;
        assert_eq!(opened(&impact).len(), 1, "{request:?}");
        for sent in [request.clone(), agreeing(request.clone(), impact.id)] {
            let answer = manager.ask(sent).await.0;
            assert_eq!(answer, Err(ErrorCode::ChannelWouldOpen), "{request:?}");
        }
    }
    world.server.shutdown().await;
}
