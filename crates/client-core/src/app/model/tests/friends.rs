//! "Amis en ligne" of the home (F372 to F375): who is listed, in which
//! order, « en vocal dans {salon} », « Voir tout ({n}) » and the click on
//! a member.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, DirectEvent, DirectPeer, DirectPeers, DirectRequest, ErrorCode, FeatureState,
    Nickname, OnlineUser, PeerMessages, ProfileRequest, RequestId, ServerMessage, Status,
    VoiceState,
};

use super::home::home;
use super::{BOB, Harness, ME, SALON, channel, user, welcome};
use crate::app::command::{Asked, Command};
use crate::app::intent::{CardAnchor, CardTarget, FriendsIntent, Intent};
use crate::app::view::{FriendsServerView, FriendsView, MainView};
use crate::connection::Welcome;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::conversations::fixtures::{direct, participant};

fn online(id: u64, nickname: &str, status: Status) -> OnlineUser {
    OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status,
        avatar: None,
    }
}

/// Server `id` named `name`, connected, its `welcome` changed by `edit`.
fn server(harness: &mut Harness, id: u32, name: &str, edit: impl FnOnce(&mut Welcome)) {
    if !harness.states.servers.contains_key(&ServerId(id)) {
        harness.connect_in_background(id, name, Role::Member);
    }
    let mut welcome = welcome(name, Role::Member);
    edit(&mut welcome);
    harness
        .states
        .servers
        .insert(ServerId(id), ServerState::from_welcome(&welcome));
}

/// Me alone online.
fn alone(welcome: &mut Welcome) {
    welcome.server.users = vec![online(ME, "alice", Status::Online)];
    welcome.server.voice_states.clear();
}

fn friends(harness: &mut Harness) -> Option<FriendsView> {
    harness.intent(Intent::OpenHome);
    home(harness).friends
}

fn names(server: &FriendsServerView) -> Vec<&str> {
    server
        .friends
        .iter()
        .map(|friend| friend.name.as_str())
        .collect()
}

fn anchor() -> CardAnchor {
    CardAnchor::new(10, 10, 800, 600)
}

/// F372: a server where I am alone is not listed; nobody anywhere, no
/// section.
#[test]
fn nobody_online_anywhere_leaves_the_section_out() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", alone);
    server(&mut harness, 2, "Deux", alone);
    assert_eq!(friends(&mut harness), None);

    server(&mut harness, 2, "Deux", |_| {});
    let view = friends(&mut harness).expect("section");
    assert_eq!(view.title, "Amis en ligne");
    let listed: Vec<_> = view.servers.iter().map(|server| server.server).collect();
    assert_eq!(listed, [ServerId(2)], "the lone server is left out");
}

/// F372: Online, Away and Do not disturb are listed, Invisible never;
/// the same person on two servers shows twice, in the order of the list.
#[test]
fn invisible_members_are_absent_and_two_servers_give_two_rows() {
    let mut harness = Harness::new();
    let members = |welcome: &mut Welcome| {
        welcome.server.users = vec![
            online(ME, "alice", Status::Online),
            online(BOB, "bob", Status::Online),
            online(3, "carl", Status::Away),
            online(4, "dave", Status::DoNotDisturb),
            online(5, "eve", Status::Invisible),
        ];
    };
    server(&mut harness, 1, "Un", members);
    server(&mut harness, 2, "Deux", members);
    let view = friends(&mut harness).expect("section");
    let servers: Vec<_> = view
        .servers
        .iter()
        .map(|server| (server.name.as_str(), names(server)))
        .collect();
    let all = vec!["bob", "carl", "dave"];
    assert_eq!(servers, [("Un", all.clone()), ("Deux", all)]);
    let statuses: Vec<_> = view.servers[0]
        .friends
        .iter()
        .map(|friend| friend.status)
        .collect();
    assert_eq!(
        statuses,
        [Status::Online, Status::Away, Status::DoNotDisturb]
    );
    assert_eq!(view.servers[0].friends[0].monogram.initials, "BO");
}

/// F373: the messages of our direct message first, the most first, then
/// the nickname; groups do not count.
#[test]
fn members_follow_the_messages_of_our_direct_message() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |welcome| {
        welcome.server.users = vec![
            online(ME, "alice", Status::Online),
            online(BOB, "bob", Status::Online),
            online(3, "Élodie", Status::Online),
            online(4, "dave", Status::Online),
            online(5, "carl", Status::Online),
        ];
        let peer = |id, messages| DirectPeer {
            user_id: user(id),
            messages: PeerMessages::new(messages).unwrap(),
        };
        welcome.server.direct_peers = DirectPeers::new(vec![peer(5, 9), peer(4, 2)]).unwrap();
    });
    let view = friends(&mut harness).expect("section");
    assert_eq!(names(&view.servers[0]), ["carl", "dave", "bob", "Élodie"]);
}

/// F374: in voice in a room I see, « en vocal dans {salon} » joins it;
/// in a room I do not see, nothing.
#[test]
fn a_member_in_voice_shows_the_room_only_if_i_see_it() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |welcome| {
        welcome.server.users.push(online(3, "carl", Status::Online));
        welcome.server.voice_states.push(VoiceState {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: user(3),
            channel_id: channel(99),
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
        });
    });
    let view = friends(&mut harness).expect("section");
    let [bob, carl] = view.servers[0].friends.as_slice() else {
        panic!("bob and carl expected: {view:?}");
    };
    let voice = bob.voice.clone().expect("bob in voice");
    assert_eq!(voice.text, "en vocal dans salon");
    assert_eq!(
        voice.join,
        Intent::JoinFromHome(ServerId(1), channel(SALON))
    );
    assert_eq!(carl.voice, None, "a room I do not see says nothing");

    let commands = harness.intent(voice.join);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::JoinVoice { server: ServerId(1), channel: joined } if *joined == channel(SALON)
    )));
    assert_eq!(harness.server_view().id, ServerId(1));
}

/// F375: 10 members, then « Voir tout (11) » shows the eleventh; the
/// home opened again folds them back.
#[test]
fn ten_members_then_see_all() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |welcome| {
        welcome.server.users = vec![online(ME, "alice", Status::Online)];
        welcome.server.voice_states.clear();
        for id in 10..20 {
            let name = format!("m{id}");
            welcome.server.users.push(online(id, &name, Status::Online));
        }
    });
    let view = friends(&mut harness).expect("section");
    assert_eq!(view.servers[0].friends.len(), 10);
    assert_eq!(view.servers[0].see_all, None, "ten: all shown");

    server(&mut harness, 1, "Un", |welcome| {
        welcome.server.users = vec![online(ME, "alice", Status::Online)];
        for id in 10..21 {
            let name = format!("m{id}");
            welcome.server.users.push(online(id, &name, Status::Online));
        }
    });
    let view = friends(&mut harness).expect("section");
    assert_eq!(view.servers[0].friends.len(), 10);
    assert_eq!(view.servers[0].see_all.as_deref(), Some("Voir tout (11)"));
    harness.intent(Intent::Friends(FriendsIntent::ShowAll(ServerId(1))));
    let view = home(&harness).friends.expect("section");
    assert_eq!(view.servers[0].friends.len(), 11);
    assert_eq!(view.servers[0].see_all, None);
    assert_eq!(
        friends(&mut harness).expect("section").servers[0]
            .friends
            .len(),
        10,
        "folded again on returning home"
    );
}

/// The `open_direct` a click sent, if any.
fn opened_direct(commands: &[Command]) -> Option<(ServerId, Asked)> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            server,
            message: ClientMessage::Direct(DirectRequest::OpenDirect { user_id }),
            asked,
        } if *user_id == user(BOB) => Some((*server, *asked)),
        _ => None,
    })
}

/// Did `commands` open bob's card (its `fetch_profile`)?
fn card_opened(harness: &Harness, commands: &[Command]) -> bool {
    let fetched = commands.iter().any(|command| {
        matches!(
            command,
            Command::Ask {
                message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id }),
                ..
            } if *user_id == user(BOB)
        )
    });
    fetched && harness.model.card().is_some()
}

/// F375: a click opens the server on our direct message.
#[test]
fn a_click_opens_our_direct_message() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |_| {});
    friends(&mut harness).expect("section");
    let target = CardTarget::new(ServerId(1), user(BOB));
    let commands = harness.intent(Intent::Friends(FriendsIntent::Open(target, anchor())));
    let (server, asked) = opened_direct(&commands).expect("open_direct");
    assert_eq!(server, ServerId(1));
    let conversation = direct(
        40,
        (participant(ME, "alice"), participant(BOB, "bob")),
        2_000,
        (None, 0),
    );
    let answer = ServerMessage::Direct(DirectEvent::Conversation {
        request_id: RequestId(1),
        conversation,
    });
    if let Some(state) = harness.states.servers.get_mut(&ServerId(1)) {
        state.apply(&answer);
    }
    let commands = harness
        .model
        .reply_arrived(ServerId(1), (asked, Ok(answer)), &harness.states);
    harness.apply_local(&commands);
    let view = harness.server_view();
    assert_eq!(view.id, ServerId(1));
    assert_eq!(view.chat().map(|chat| chat.id), Some(channel(40)));
}

/// F375: direct messages disabled, the click opens the card; refused
/// (« MP impossible. ») for whatever reason, the card opens too.
#[test]
fn a_click_opens_the_card_when_no_direct_message_is_possible() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |welcome| {
        welcome.server.features.direct_messages = FeatureState::Disabled;
    });
    friends(&mut harness).expect("section");
    let target = CardTarget::new(ServerId(1), user(BOB));
    let commands = harness.intent(Intent::Friends(FriendsIntent::Open(target, anchor())));
    assert_eq!(opened_direct(&commands), None);
    assert!(card_opened(&harness, &commands));
    assert!(matches!(harness.view().main, MainView::Home(_)));

    for code in [
        ErrorCode::DirectUnavailable,
        ErrorCode::DirectMessagesDisabled,
    ] {
        let mut harness = Harness::new();
        server(&mut harness, 1, "Un", |_| {});
        friends(&mut harness).expect("section");
        let commands = harness.intent(Intent::Friends(FriendsIntent::Open(target, anchor())));
        let (_, asked) = opened_direct(&commands).expect("open_direct");
        let refused = Err(RequestError::Rejected(code.clone()));
        let commands = harness
            .model
            .reply_arrived(ServerId(1), (asked, refused), &harness.states);
        assert!(card_opened(&harness, &commands), "{code:?}");
    }
}

/// F375: refused after the screen changed, or with a window opened
/// since, the card does not open.
#[test]
fn a_late_refusal_opens_no_card() {
    let target = CardTarget::new(ServerId(1), user(BOB));
    let refused = || Err(RequestError::Rejected(ErrorCode::DirectUnavailable));
    for leave in [Intent::SelectServer(ServerId(1)), Intent::OpenSettings] {
        let mut harness = Harness::new();
        server(&mut harness, 1, "Un", |_| {});
        friends(&mut harness).expect("section");
        let commands = harness.intent(Intent::Friends(FriendsIntent::Open(target, anchor())));
        let (_, asked) = opened_direct(&commands).expect("open_direct");
        harness.intent(leave.clone());
        let commands =
            harness
                .model
                .reply_arrived(ServerId(1), (asked, refused()), &harness.states);
        assert!(!card_opened(&harness, &commands), "{leave:?}");
        assert!(harness.model.card().is_none(), "{leave:?}");
    }
}

/// F372, as it stands: a member I blocked is still listed.
#[test]
fn a_member_i_blocked_is_still_listed() {
    let mut harness = Harness::new();
    server(&mut harness, 1, "Un", |welcome| {
        welcome.blocked = disvoice_protocol::BlockedIds::new(vec![user(BOB)]).unwrap();
    });
    let view = friends(&mut harness).expect("section");
    assert_eq!(names(&view.servers[0]), ["bob"]);
}
