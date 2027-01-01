//! The settings of the channels over the wire (F604, F611, F613), against a
//! real server: an admin reads them, sets them at each level and gives them
//! back; the others only learn what it changes for them.

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use common::roles::{EVERYONE, MEMBER, grant, role_id};
use common::settings::{Whom, agreeing, allow, allow_roles, may, reset, reset_all, set, set_in};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    CategoryId, ChannelAction, ChannelId, ChannelInfo, ClientMessage, ErrorCode, Followed,
    HistoryMode, Position, RoleId, RoleRequest, ScopeSettings, ServerMessage, ServerRight,
    SettingExceptions, SettingKey, SettingState, SettingValue, SettingsEvent, SettingsRequest,
    SettingsScope, Status,
};
use files_common::Session;
use last_seen_common::World;
use role_common::FIRST_CREATED;

const CHANNELS: &str = "[[channels]]\nname = \"seul\"\ntype = \"text\"\n\
     [[categories]]\nname = \"Jeux\"\n\
     [[categories.channels]]\nname = \"jeu\"\ntype = \"voice\"\n\
     [[categories.channels]]\nname = \"fermé\"\ntype = \"voice\"\nview = []\n";

const CHANGED: ServerMessage = ServerMessage::Settings(SettingsEvent::SettingsChanged);

async fn world() -> World {
    let admin = Client::new();
    let config = config_with_admin(&admin, CHANNELS);
    World::open_with(config, admin, tempfile::tempdir().unwrap()).await
}

fn in_channel(channel_id: ChannelId) -> SettingsScope {
    SettingsScope::Channel { channel_id }
}

fn in_category(session: &Session) -> SettingsScope {
    let category_id = session.server.categories[0].id;
    SettingsScope::Category { category_id }
}

fn fetch(scope: SettingsScope) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::FetchSettings { scope })
}

/// The settings of a scope, as an admin reads them.
async fn read(session: &mut Session, wanted: SettingsScope) -> ScopeSettings {
    let (answer, before) = session.ask(fetch(wanted)).await;
    assert_eq!(answer, Ok(()));
    let told = |message: &ServerMessage| match message {
        ServerMessage::Settings(SettingsEvent::Settings { scope, settings }) => {
            assert_eq!(*scope, wanted);
            Some((**settings).clone())
        }
        _ => None,
    };
    if let Some(settings) = before.iter().find_map(told) {
        return settings;
    }
    let message = session.wait_for(|message| told(message).is_some()).await;
    told(&message).unwrap()
}

/// Who sees, in these settings.
fn view(settings: &ScopeSettings) -> (SettingState<Vec<RoleId>>, SettingExceptions) {
    let lists = settings.allowed.as_slice();
    let list = lists
        .iter()
        .find(|list| list.action == ChannelAction::View)
        .unwrap();
    let plain = |followed: &Followed<_>| {
        let value: &disvoice_protocol::RoleIds = &followed.value;
        Followed {
            value: value.as_slice().to_vec(),
            from: followed.from,
        }
    };
    let state = match &list.roles.state {
        SettingState::Own { value, above } => SettingState::Own {
            value: value.as_slice().to_vec(),
            above: above.as_ref().map(plain),
        },
        SettingState::Followed(followed) => SettingState::Followed(plain(followed)),
    };
    (state, list.roles.exceptions)
}

fn from(roles: &[u64], from: SettingsScope) -> Followed<Vec<RoleId>> {
    let value = roles.iter().copied().map(role_id).collect();
    Followed { value, from }
}

/// Next channels told to `session`.
async fn layout(session: &mut Session) -> Vec<ChannelInfo> {
    let is_layout =
        |message: &ServerMessage| matches!(message, ServerMessage::LayoutChanged { .. });
    match session.wait_for(is_layout).await {
        ServerMessage::LayoutChanged { channels, .. } => channels,
        other => panic!("layout expected, got {other:?}"),
    }
}

/// F604, F611: a list set for the server, for a category, then for a channel;
/// each time, the admins read where it comes from and who does not follow, and
/// a member is told what it changes for them. Then it is given back.
#[tokio::test]
async fn a_list_is_set_at_each_level_then_given_back() {
    let mut world = world().await;
    let mut member = world.enter(&Client::new(), "alice", Status::Online).await;
    let admin = &mut world.admin;
    let (jeu, closed) = (admin.channel("jeu"), admin.channel("fermé"));
    let (server, category) = (SettingsScope::Server, in_category(admin));
    let everyone = |scope| from(&[EVERYONE], scope);
    let (state, exceptions) = view(&read(admin, server).await);
    let own = SettingState::Own {
        value: vec![role_id(EVERYONE)],
        above: None,
    };
    assert_eq!(state, own);
    assert_eq!(exceptions, SettingExceptions::One { channel_id: closed });
    let (state, _) = view(&read(admin, in_channel(jeu)).await);
    assert_eq!(state, SettingState::Followed(everyone(server)));

    // The category closes: nobody but the admins sees the channel any more.
    let close = allow(ChannelAction::View, Whom::Admins);
    admin.ask(set(category, close.clone())).await.0.unwrap();
    admin.wait_for(|message| *message == CHANGED).await;
    let seen = layout(&mut member).await;
    assert!(seen.iter().all(|channel| channel.name.as_str() != "jeu"));
    let (state, _) = view(&read(admin, in_channel(jeu)).await);
    assert_eq!(state, SettingState::Followed(from(&[], category)));
    let (state, exceptions) = view(&read(admin, category).await);
    let above = Some(everyone(server));
    let empty = SettingState::Own {
        value: Vec::new(),
        above,
    };
    assert_eq!(state, empty, "an empty list is a list of its own");
    assert_eq!(exceptions, SettingExceptions::One { channel_id: closed });

    // The channel opens again, whatever its category says.
    let open = allow(ChannelAction::View, Whom::Everyone);
    admin.ask(set_in(jeu, open)).await.0.unwrap();
    let seen = layout(&mut member).await;
    assert!(may(&seen, "jeu", ChannelAction::View));
    let (_, exceptions) = view(&read(admin, server).await);
    assert_eq!(exceptions, SettingExceptions::Several { count: 2 });

    // One setting given back, then all of them.
    let key = SettingKey::Allowed {
        action: ChannelAction::View,
    };
    admin.ask(reset(in_channel(jeu), key)).await.0.unwrap();
    let seen = layout(&mut member).await;
    assert!(seen.iter().all(|channel| channel.name.as_str() != "jeu"));
    admin.agree(reset_all(category)).await;
    let seen = layout(&mut member).await;
    assert!(may(&seen, "jeu", ChannelAction::View));
    let refused = admin.ask(reset(server, key)).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidState), "nothing above");
    world.server.shutdown().await;
}

/// F611: the other settings reach everybody as they apply, wherever they are
/// set.
#[tokio::test]
async fn the_value_that_applies_is_told_to_everyone() {
    let mut world = world().await;
    let mut member = world.enter(&Client::new(), "alice", Status::Online).await;
    let admin = &mut world.admin;
    let history = |history| SettingValue::History { history };
    let full = history(HistoryMode::Full);
    let category = in_category(admin);
    admin.ask(set(category, full.clone())).await.0.unwrap();
    let modes = |channels: &[ChannelInfo]| -> Vec<_> {
        channels.iter().map(|channel| channel.history).collect()
    };
    let (since, full_mode) = (HistoryMode::SinceJoin, HistoryMode::Full);
    assert_eq!(modes(&layout(&mut member).await), [since, full_mode]);
    admin.ask(set(SettingsScope::Server, full)).await.0.unwrap();
    assert_eq!(modes(&layout(&mut member).await), [full_mode; 2]);
    // The category keeps its own value.
    let since_join = set(SettingsScope::Server, history(since));
    admin.ask(since_join).await.0.unwrap();
    assert_eq!(modes(&layout(&mut member).await), [since, full_mode]);
    world.server.shutdown().await;
}

/// Every request on the settings.
fn requests(scope: SettingsScope) -> Vec<ClientMessage> {
    let open = allow(ChannelAction::View, Whom::Everyone);
    vec![
        fetch(scope),
        set(scope, open),
        reset(scope, SettingKey::History),
        reset_all(scope),
    ]
}

/// F599, F604: « Gérer les canaux » reads no list and sets nothing, no more
/// than any right that is not the admins'; and no list, no count of settings,
/// no `settings_changed` ever reaches them.
#[tokio::test]
async fn the_settings_are_for_the_admins_alone() {
    let mut world = world().await;
    let rights = [ServerRight::ManageChannels, ServerRight::GiveRoles];
    let mut manager = world.holder(FIRST_CREATED, &rights).await;
    let admin = &mut world.admin;
    let hidden = admin.channel("fermé");
    let category = in_category(admin);
    let unknown = in_channel(ChannelId::new(999).unwrap());
    for scope in [SettingsScope::Server, category, in_channel(hidden), unknown] {
        for request in requests(scope) {
            let refused = manager.ask(request.clone()).await.0;
            assert_eq!(refused, Err(ErrorCode::Forbidden), "{request:?}");
        }
    }
    let list = allow_roles(ChannelAction::Write, &[MEMBER]);
    admin.ask(set(category, list)).await.0.unwrap();
    let (_, told) = manager.ask(fetch(category)).await;
    let (before, seen) = (told.len(), manager.server.channels.clone());
    let told_of_settings = told
        .iter()
        .any(|message| matches!(message, ServerMessage::Settings(_)));
    assert!(!told_of_settings, "{before} messages");
    assert!(seen.iter().all(|channel| channel.own_settings.is_none()));
    let layouts = told.iter().filter_map(|message| match message {
        ServerMessage::LayoutChanged { channels, .. } => Some(channels),
        _ => None,
    });
    for channels in layouts {
        assert!(
            channels
                .iter()
                .all(|channel| channel.own_settings.is_none())
        );
    }
    let admin = &admin.server.channels;
    assert!(admin.iter().all(|channel| channel.own_settings.is_some()));
    world.server.shutdown().await;
}

/// The refusals of an admin: what does not exist, and the roles that no list
/// has (X194).
#[tokio::test]
async fn an_admin_is_refused_what_makes_no_sense() {
    let mut world = world().await;
    let admin = &mut world.admin;
    let (seul, unknown) = (admin.channel("seul"), ChannelId::new(999).unwrap());
    let nowhere = SettingsScope::Category {
        category_id: CategoryId::new(999).unwrap(),
    };
    let speak = allow(ChannelAction::Speak, Whom::Members);
    let list = |role| allow_roles(ChannelAction::View, &[role]);
    let cases = [
        (set_in(unknown, list(MEMBER)), ErrorCode::NotFound),
        (set(nowhere, list(MEMBER)), ErrorCode::NotFound),
        (fetch(nowhere), ErrorCode::NotFound),
        (set_in(seul, speak), ErrorCode::InvalidState),
        (set_in(seul, list(999)), ErrorCode::NotFound),
        (set_in(seul, list(1)), ErrorCode::InvalidState),
        (set_in(seul, list(2)), ErrorCode::InvalidState),
    ];
    for (request, code) in cases {
        let answer = admin.ask(request.clone()).await.0;
        assert_eq!(answer, Err(code), "{request:?}");
    }
    world.server.shutdown().await;
}

/// F596, X196: a deleted role leaves the lists, and the one it was alone in
/// stays a list of its own, closed to all but the admins; they are told that
/// the settings changed.
#[tokio::test]
async fn a_deleted_role_leaves_the_lists() {
    let mut world = world().await;
    let mut holder = world.holder(FIRST_CREATED, &[]).await;
    let admin = &mut world.admin;
    let closed = admin.channel("fermé");
    let only = allow_roles(ChannelAction::View, &[FIRST_CREATED]);
    admin.ask(set_in(closed, only)).await.0.unwrap();
    let seen = layout(&mut holder).await;
    assert!(may(&seen, "fermé", ChannelAction::View));
    admin.wait_for(|message| *message == CHANGED).await;
    let role_id = role_id(FIRST_CREATED);
    let delete = ClientMessage::Roles(RoleRequest::DeleteRole {
        role_id,
        confirmed: None,
    });
    let asked = admin.ask(delete.clone()).await.0;
    let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
        panic!("{asked:?}");
    };
    let (answer, mut told) = admin.ask(agreeing(delete, impact.id)).await;
    answer.unwrap();
    if !told.contains(&CHANGED) {
        told.push(admin.wait_for(|message| *message == CHANGED).await);
    }
    let seen = layout(&mut holder).await;
    assert!(seen.iter().all(|channel| channel.name.as_str() != "fermé"));
    let (state, _) = view(&read(admin, in_channel(closed)).await);
    assert!(matches!(state, SettingState::Own { value, .. } if value.is_empty()));
    world.server.shutdown().await;
}

/// F613: a channel moved by an admin keeps its own values and takes those of
/// its new place for the rest.
#[tokio::test]
async fn a_moved_channel_follows_its_new_place() {
    let mut world = world().await;
    let mut member = world.enter(&Client::new(), "alice", Status::Online).await;
    world
        .admin
        .ask(grant(member.user_id, MEMBER))
        .await
        .0
        .unwrap();
    let admin = &mut world.admin;
    let (seul, category) = (admin.channel("seul"), in_category(admin));
    let own = allow(ChannelAction::React, Whom::Admins);
    admin.ask(set_in(seul, own)).await.0.unwrap();
    layout(&mut member).await;
    let closed = allow(ChannelAction::Write, Whom::Admins);
    admin.ask(set(category, closed)).await.0.unwrap();
    let seen = layout(&mut member).await;
    let can = |seen: &[ChannelInfo]| {
        [ChannelAction::Write, ChannelAction::React].map(|action| may(seen, "seul", action))
    };
    assert_eq!(can(&seen), [true, false]);
    let SettingsScope::Category { category_id } = category else {
        panic!("a category");
    };
    let move_to = |category_id| ClientMessage::MoveChannel {
        channel_id: seul,
        category_id,
        position: Position(0),
        confirmed: None,
    };
    admin.ask(move_to(Some(category_id))).await.0.unwrap();
    assert_eq!(can(&layout(&mut member).await), [false, false]);
    admin.ask(move_to(None)).await.0.unwrap();
    assert_eq!(can(&layout(&mut member).await), [true, false]);
    world.server.shutdown().await;
}
