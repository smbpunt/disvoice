//! A displayed conversation (F316, F317, F325, F333, F378): its files and
//! GIFs, its mentions, hiding it and opening it again, renames.

use crate::state::Role;
use crate::state::rights::fixtures::without;
use disvoice_protocol::{
    AvatarId, ChannelAction, ClientMessage, DirectEvent, DirectRequest, History, HistoryState,
    MessageBody, MessageContent, MessageId, Nickname, OnlineUser, PinnedMessages, ProfileEvent,
    ServerMessage, Status,
};

use super::super::member_card::{card, open_card, open_with, profile};
use super::super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, user};
use super::{
    BOB_PLACE, SERVER, answer, listed, listed_as, names, open, place, said, section, with_bob,
};
use crate::app::command::{Asked, Command, Purpose};
use crate::app::intent::{Intent, MemberCardIntent};
use crate::app::model::candidates;
use crate::app::model::gifs::tab_allowed;
use crate::app::view::{Look, PinsButton};

/// No channel lets me send files.
fn files_closed(harness: &mut Harness) {
    let state = harness.states.servers.get(&SERVER).unwrap();
    let categories = state.categories().to_vec();
    let channels = state
        .channels()
        .iter()
        .map(|info| {
            let mut info = info.clone();
            info.can = without(info.can, &[ChannelAction::SendFiles]);
            info
        })
        .collect();
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
}

/// F317: "Attach" and the GIF tab are there in a conversation even when
/// the channels refuse files.
#[test]
fn attach_and_gifs_stay_in_a_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    files_closed(&mut harness);
    let attach = |harness: &Harness| {
        let view = harness.server_view();
        view.chat()
            .and_then(|chat| chat.composer.files.attach.clone())
    };
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(attach(&harness), None, "closed in the channel");
    open(&mut harness, BOB_PLACE);
    assert!(attach(&harness).is_some());
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert!(tab_allowed(state, place(BOB_PLACE)));
    assert!(!tab_allowed(state, channel(ANNONCES)));
}

/// F316: `@tous` is neither proposed, even to an admin, nor highlighted;
/// the nicknames proposed are those of the participants only.
#[test]
fn mentions_are_the_participants_only() {
    let mut harness = listed_as(Role::Admin, vec![with_bob(2_000, false)]);
    harness.message(
        SERVER,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: user(3),
                nickname: Nickname::new("carl").unwrap(),
                standing: crate::state::role::fixtures::standing(Role::Member),
                status: Status::Online,
                avatar: None,
            },
        },
    );
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(candidates(state, place(BOB_PLACE)), ["bob"]);
    let in_channel = candidates(state, channel(DISCUSSION));
    assert!(in_channel.contains(&"carl".to_owned()) && in_channel.contains(&"tous".to_owned()));

    open(&mut harness, BOB_PLACE);
    let mut everyone = said(90, BOB_PLACE, (BOB, "bob"), 3_000);
    everyone.content = MessageContent::text(MessageBody::new("@tous à table").unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: everyone });
    let view = harness.server_view();
    let shown = view.chat().unwrap().messages.last().unwrap().clone();
    assert!(!shown.mentions_me);
    assert!(
        shown
            .text
            .runs()
            .all(|run| !matches!(run.look, Look::Everyone(_)))
    );
}

/// F325: "Hide" asks the server; closed, the conversation leaves the
/// list and the centre; it comes back at the next message.
#[test]
fn a_hidden_conversation_comes_back_at_a_message() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let hide = section(&harness).rows[0].hide.clone();
    assert_eq!(hide.0, "Masquer");
    let commands = harness.intent(hide.1);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Request {
            message: ClientMessage::Direct(DirectRequest::HideConversation { channel_id }),
            purpose: Purpose::HideConversation,
            ..
        } if *channel_id == place(BOB_PLACE)
    )));
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(BOB_PLACE),
        }),
    );
    assert!(section(&harness).rows.is_empty());
    let shown = harness.server_view().chat().map(|chat| chat.id);
    assert_ne!(shown, Some(place(BOB_PLACE)));

    let next = said(91, BOB_PLACE, (BOB, "bob"), 5_000);
    let conversation = super::direct(
        BOB_PLACE,
        super::with(BOB, "bob"),
        5_000,
        (Some(next.clone()), 1),
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }),
    );
    harness.message(SERVER, ServerMessage::MessageCreated { message: next });
    assert_eq!(names(&section(&harness)), ["bob"]);
    assert_eq!(section(&harness).rows[0].unread.as_deref(), Some("1"));
}

/// F325, F378: hidden, our conversation comes back when I open it again
/// from bob's card, which shows it.
#[test]
fn the_card_opens_the_conversation_again() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    let hide = section(&harness).rows[0].hide.1.clone();
    harness.intent(hide);
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(BOB_PLACE),
        }),
    );
    assert!(section(&harness).rows.is_empty(), "hidden");
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let button = card(&harness).direct.expect("button for another");
    assert_eq!(button.label, "Envoyer un message privé");
    let commands = harness.intent(Intent::MemberCard(MemberCardIntent::SendDirect));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Ask {
            message: ClientMessage::Direct(DirectRequest::OpenDirect { user_id }),
            asked: Asked::OpenDirect,
            ..
        } if *user_id == user(BOB)
    )));
    assert!(harness.model.card().is_none(), "the card closes");
    answer(
        &mut harness,
        Asked::OpenDirect,
        ServerMessage::Direct(DirectEvent::Conversation {
            request_id: disvoice_protocol::RequestId(2),
            conversation: with_bob(2_000, false),
        }),
    );
    assert_eq!(names(&section(&harness)), ["bob"]);
    let view = harness.server_view();
    assert_eq!(view.chat().map(|chat| chat.id), Some(place(BOB_PLACE)));
}

/// F378: no such button on my own card.
#[test]
fn my_own_card_has_no_direct_button() {
    let mut harness = listed(Vec::new());
    harness.intent(open_card(ME));
    assert_eq!(card(&harness).direct, None);
    let commands = harness.intent(Intent::MemberCard(MemberCardIntent::SendDirect));
    assert!(commands.is_empty());
}

/// F333: a new nickname or picture of bob is seen in the list, the title
/// and the participants.
#[test]
fn a_rename_shows_in_the_list_and_the_title() {
    let mut harness = listed(vec![with_bob(2_000, true)]);
    open(&mut harness, BOB_PLACE);
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::NicknameChanged {
            user_id: user(BOB),
            nickname: Nickname::new("robert").unwrap(),
        }),
    );
    let avatar = AvatarId::new("p9").unwrap();
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::AvatarChanged {
            user_id: user(BOB),
            avatar: Some(avatar.clone()),
        }),
    );
    let view = harness.server_view();
    assert_eq!(view.direct.as_ref().unwrap().rows[0].name, "robert");
    assert_eq!(view.chat().unwrap().title.text, "robert");
    let names: Vec<&str> = view
        .members
        .members
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names, ["alice", "robert"]);
    let state = harness.states.servers.get(&SERVER).unwrap();
    let listed = state.conversations().get(place(BOB_PLACE)).unwrap();
    assert_eq!(listed.participants()[1].avatar, Some(avatar));
}

/// F316: `@all` received in a conversation is not highlighted: the
/// client refuses it there, whatever the server says.
#[test]
fn everyone_is_not_highlighted_in_a_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let mut message = said(92, BOB_PLACE, (BOB, "bob"), 3_000);
    message.content = MessageContent::text(MessageBody::new("@tous ce soir").unwrap());
    message.mentions = disvoice_protocol::MentionSet::Everyone;
    harness.message(SERVER, ServerMessage::MessageCreated { message });
    let shown = super::super::pins::shown(&harness, 92);
    let looks: Vec<Look> = shown.text.runs().map(|run| run.look.clone()).collect();
    assert!(!looks.is_empty());
    assert!(!looks.iter().any(|look| matches!(look, Look::Everyone(_))));
}

/// F218: a conversation has the button of its pinned messages like a
/// channel, from the first one to the last one.
#[test]
fn the_pins_button_follows_the_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let button = |harness: &Harness| harness.server_view().chat().expect("chat").pins;
    let id = |value| MessageId::new(value).unwrap();
    let page = |pinned: Vec<MessageId>| {
        ServerMessage::History(History {
            channel_id: place(BOB_PLACE),
            messages: Vec::new(),
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
            pins: PinnedMessages::new(pinned).unwrap(),
        })
    };
    harness.message(SERVER, page(Vec::new()));
    assert_eq!(button(&harness), PinsButton::Hidden);
    harness.message(
        SERVER,
        ServerMessage::MessagePinned {
            channel_id: place(BOB_PLACE),
            message_id: id(7),
        },
    );
    assert_eq!(button(&harness), PinsButton::Closed);
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: place(BOB_PLACE),
            message_id: id(7),
        },
    );
    assert_eq!(button(&harness), PinsButton::Hidden);
}
