//! Channels and chat: categories and participants (F10–F12), messages (F30,
//! F31), history (F32), editing and deletion (F33, F34), real
//! time and unreads (F35), chat of a voice channel without joining it (F06).

use crate::state::Role;
use disvoice_protocol::{
    ChannelAction, ChatMessage, ClientMessage, History, HistoryState, MAX_MESSAGE_CHARS,
    MessageBody, PinnedMessages, ServerMessage, Timestamp,
};

use super::attach::{notice, set_list};
use super::message_menu::offered;
use super::{
    ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, history_request, message, message_id,
};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent};
use crate::app::view::MessageAction::{Delete, Edit};
use crate::app::view::{ChannelKindView, ChatKindView, ChatView, HistoryView};
use crate::servers::{RequestError, ServerId};

const SERVER: ServerId = ServerId(1);

fn chat(harness: &Harness) -> ChatView {
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
}

/// History page of `count` messages from bob, from most recent to
/// oldest, under `below`.
fn page(channel_id: u64, below: u64, count: u64, state: HistoryState) -> ServerMessage {
    ServerMessage::History(History {
        channel_id: channel(channel_id),
        messages: (below - count..below)
            .rev()
            .map(|id| message(id, channel_id, BOB))
            .collect(),
        older: state,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    })
}

fn created(harness: &mut Harness, message: ChatMessage) -> Vec<Command> {
    harness.message(SERVER, ServerMessage::MessageCreated { message })
}

fn requests(commands: &[Command]) -> Vec<&ClientMessage> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request { message, .. } => Some(message),
            _ => None,
        })
        .collect()
}

#[test]
fn channels_are_grouped_by_category_with_voice_participants() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let groups = harness.server_view().groups;
    let names: Vec<(Option<&str>, Vec<&str>)> = groups
        .iter()
        .map(|group| {
            let channels = group
                .channels
                .iter()
                .map(|item| item.name.as_str())
                .collect();
            (group.name.as_deref(), channels)
        })
        .collect();
    assert_eq!(
        names,
        [
            (None, vec!["annonces"]),
            (Some("Jeux"), vec!["discussion", "salon"]),
            (Some("Vide"), vec![]),
        ]
    );
    let salon = &groups[1].channels[1];
    assert_eq!(salon.kind, ChannelKindView::Voice);
    assert_eq!(participant_names(&salon.participants), ["bob"]);
    assert_eq!(groups[1].channels[0].kind, ChannelKindView::Text);
    assert_eq!(groups[1].channels[0].unread.as_deref(), Some("2"));
    assert!(groups[0].channels[0].selected);
    // Live presence, without joining the channel (F12).
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: super::user(ME),
            channel_id: channel(SALON),
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    let salon = &harness.server_view().groups[1].channels[1];
    assert_eq!(participant_names(&salon.participants), ["alice", "bob"]);
}

#[test]
fn history_loads_by_pages_of_50_going_up() {
    let mut harness = Harness::new();
    let commands = harness.connect(1, "Un", Role::Member);
    assert_eq!(history_request(&commands), Some((channel(ANNONCES), None)));
    assert_eq!(chat(&harness).history, HistoryView::Loading);
    assert!(harness.intent(Intent::LoadOlder).is_empty());
    harness.message(SERVER, page(ANNONCES, 201, 50, HistoryState::More));
    let view = chat(&harness);
    assert_eq!(view.history, HistoryView::More);
    assert_eq!(view.messages.len(), 50);
    assert_eq!(view.messages[0].id, message_id(151));
    let older = harness.intent(Intent::LoadOlder);
    assert_eq!(
        history_request(&older),
        Some((channel(ANNONCES), Some(message_id(151))))
    );
    harness.message(SERVER, page(ANNONCES, 151, 3, HistoryState::Complete));
    let view = chat(&harness);
    assert_eq!(view.history, HistoryView::Complete);
    assert_eq!(view.messages.len(), 53);
    assert!(harness.intent(Intent::LoadOlder).is_empty());
}

#[test]
fn messages_show_author_date_and_time() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    created(&mut harness, message(5, ANNONCES, BOB));
    let shown = &chat(&harness).messages[0];
    assert_eq!(shown.author, "bob");
    assert_eq!(shown.time, "27/11/2026 13:05");
    assert_eq!(shown.body, "message 5");
    assert!(!shown.edited);
}

#[test]
fn plain_text_drafts_are_sent_up_to_2000_chars() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Edit(
        Field::Composer,
        "x".repeat(MAX_MESSAGE_CHARS + 1),
    ));
    assert!(harness.intent(Intent::SendDraft).is_empty());
    let composer = chat(&harness).composer;
    assert!(composer.over_limit && composer.error.is_some());
    assert_eq!(composer.counter, "2001 / 2000");
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    let commands = harness.intent(Intent::Submit(Field::Composer));
    assert_eq!(
        requests(&commands),
        [&ClientMessage::SendMessage {
            channel_id: channel(ANNONCES),
            content: disvoice_protocol::OutgoingContent::text(MessageBody::new("salut").unwrap()),
            reply_to: None,
        }]
    );
    let draft = chat(&harness).composer.draft;
    assert_eq!(draft.text, "");
    assert!(draft.revision > 0);
}

#[test]
fn failed_send_gives_the_draft_back() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Edit(Field::Composer, "perdu ?".into()));
    harness.intent(Intent::SendDraft);
    let body = MessageBody::new("perdu ?").unwrap();
    harness.model.request_failed(
        SERVER,
        Purpose::Send(channel(ANNONCES), body),
        &RequestError::NotConnected,
    );
    let view = harness.view();
    assert_eq!(chat(&harness).composer.draft.text, "perdu ?");
    assert!(view.said().unwrap().starts_with("Message non envoyé"));
}

#[test]
fn authors_edit_their_messages_which_then_show_edited() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    created(&mut harness, message(5, ANNONCES, ME));
    created(&mut harness, message(6, ANNONCES, BOB));
    let own = offered(&mut harness, 5);
    assert!(own.contains(&Edit) && own.contains(&Delete));
    let other = offered(&mut harness, 6);
    assert!(!other.contains(&Edit) && !other.contains(&Delete));
    harness.intent(Intent::StartEdit(message_id(6)));
    assert!(!chat(&harness).composer.editing);
    harness.intent(Intent::StartEdit(message_id(5)));
    let view = chat(&harness);
    assert!(view.composer.editing && view.messages[0].editing);
    assert_eq!(view.composer.draft.text, "message 5");
    harness.intent(Intent::Edit(Field::Composer, "corrigé".into()));
    let commands = harness.intent(Intent::SendDraft);
    assert_eq!(
        requests(&commands),
        [&ClientMessage::EditMessage {
            message_id: message_id(5),
            body: Some(MessageBody::new("corrigé").unwrap()),
            remove_attachments: disvoice_protocol::FileIds::default(),
        }]
    );
    let mut edited = message(5, ANNONCES, ME);
    edited.content = disvoice_protocol::MessageContent::text(MessageBody::new("corrigé").unwrap());
    edited.edited_at = Some(Timestamp(1_795_784_800_000));
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    let shown = &chat(&harness).messages[0];
    assert!(shown.edited);
    assert_eq!(shown.body, "corrigé");
    // Esc abandons an edit.
    harness.intent(Intent::StartEdit(message_id(5)));
    harness.intent(Intent::Cancel);
    assert!(!chat(&harness).composer.editing);
}

/// F605: where the server says that I may not write, nothing leaves, the banner
/// says it and my text stays; with the right back, it is sent.
#[test]
fn a_draft_stays_where_i_may_not_write() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Edit(Field::Composer, "bonjour".into()));
    set_list(&mut harness, ChannelAction::Write, false);
    assert!(harness.intent(Intent::SendDraft).is_empty());
    let said = notice(&harness).unwrap();
    assert!(said.starts_with("Message non envoyé"), "{said}");
    assert_eq!(chat(&harness).composer.draft.text, "bonjour");
    set_list(&mut harness, ChannelAction::Write, true);
    assert_eq!(requests(&harness.intent(Intent::SendDraft)).len(), 1);
}

#[test]
fn deletion_is_for_authors_and_admins() {
    let mut member = Harness::new();
    member.connect(1, "Un", Role::Member);
    created(&mut member, message(5, ANNONCES, ME));
    created(&mut member, message(6, ANNONCES, BOB));
    assert!(
        member
            .intent(Intent::DeleteMessage(message_id(6)))
            .is_empty()
    );
    let own = member.intent(Intent::DeleteMessage(message_id(5)));
    assert_eq!(
        requests(&own),
        [&ClientMessage::DeleteMessage {
            message_id: message_id(5)
        }]
    );
    let mut admin = Harness::new();
    admin.connect(1, "Un", Role::Admin);
    created(&mut admin, message(6, ANNONCES, BOB));
    assert!(offered(&mut admin, 6).contains(&Delete));
    let commands = admin.intent(Intent::DeleteMessage(message_id(6)));
    assert_eq!(requests(&commands).len(), 1);
    admin.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(6),
        },
    );
    assert!(chat(&admin).messages.is_empty());
}

#[test]
fn live_messages_count_as_unread_until_their_channel_is_shown() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    // Displayed channel: read right away.
    let commands = created(&mut harness, message(30, ANNONCES, BOB));
    assert!(matches!(
        commands.as_slice(),
        [Command::MarkRead { message, .. }] if *message == message_id(30)
    ));
    assert_eq!(chat(&harness).messages.len(), 1);
    // Autre canal : non-lu de plus.
    assert!(created(&mut harness, message(31, DISCUSSION, BOB)).is_empty());
    let unread = |harness: &Harness| {
        let view = harness.server_view();
        view.groups[1].channels[0].unread.clone()
    };
    assert_eq!(unread(&harness).as_deref(), Some("3"));
    assert_eq!(harness.view().servers[0].unread.as_deref(), Some("3"));
    // One's own messages do not count.
    created(&mut harness, message(32, DISCUSSION, ME));
    assert_eq!(unread(&harness).as_deref(), Some("3"));
    // Opening the channel marks it read up to the last message.
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::MarkRead { message, .. } if *message == message_id(32)
    )));
    assert_eq!(unread(&harness), None);
    assert_eq!(harness.view().servers[0].unread, None);
}

#[test]
fn voice_channel_chat_is_readable_without_joining() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let commands = harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(history_request(&commands), Some((channel(SALON), None)));
    harness.message(SERVER, page(SALON, 11, 2, HistoryState::Complete));
    let view = chat(&harness);
    assert_eq!(view.kind, ChatKindView::Channel(ChannelKindView::Voice));
    assert_eq!(view.title.text, "salon");
    assert_eq!(view.messages.len(), 2);
    assert!(view.composer.enabled);
}

#[test]
fn each_channel_keeps_its_own_draft() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Edit(Field::Composer, "pour annonces".into()));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat(&harness).composer.draft.text, "");
    harness.intent(Intent::Edit(Field::Composer, "pour discussion".into()));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(chat(&harness).composer.draft.text, "pour annonces");
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat(&harness).composer.draft.text, "pour discussion");
}

#[test]
fn focus_goes_to_the_open_window_then_back_to_the_composer() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert_eq!(harness.view().focus, Some(Field::Composer));
    harness.intent(Intent::OpenAddServer);
    assert_eq!(harness.view().focus, Some(Field::Host));
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().focus, Some(Field::Composer));
}

fn participant_names(participants: &[crate::app::view::ParticipantView]) -> Vec<&str> {
    participants
        .iter()
        .map(|participant| participant.name.as_str())
        .collect()
}
