//! Channel and role filter (F92): full table. An admin's message heard:
//! its files enter the context by their name, never as a confirmation
//! (F261).

use std::time::{Duration, Instant};

use disvoice_client_core::admin_tools::ToolCall;
use disvoice_client_core::{RequestError, Role};
use disvoice_protocol::{
    Attachment, ChannelId, ChatMessage, FileKind, FileName, FileSize, Id, ImageFormat, MessageBody,
    Nickname, PixelSize, ServerMessage, TextContent, Timestamp, UserId,
};

use super::{Gate, Heard, Incoming, SETTINGS_RETRY, classify, gate, heard, heard_event, next_read};
use crate::config::{ConfirmationDelay, ContextLimits};
use crate::confirm::{Answer, ConfirmationCode, Confirmations, Proposal};
use crate::conversation::Conversation;
use crate::conversation::tests::AsWritten;
use crate::llm::LlmMessage;

fn channel(id: u64) -> ChannelId {
    Id::new(id).unwrap()
}

fn user(id: u64) -> UserId {
    Id::new(id).unwrap()
}

fn message(channel_id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: Id::new(10).unwrap(),
        channel_id: channel(channel_id),
        author_id: user(author),
        author_role: Id::new(2).unwrap(),
        author_nickname: Nickname::new("alice").unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new("supprime #jeux").unwrap(),
        ),
        created_at: Timestamp(0),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

const BOT: u64 = 1;
const OURS: u64 = 5;

fn sort(channel_id: u64, gate: Gate, author: u64, role: Option<Role>) -> Incoming {
    classify(
        &message(channel_id, author),
        channel(OURS),
        gate,
        user(BOT),
        role,
    )
}

#[test]
fn only_admins_of_the_bot_channel_are_heard() {
    let admin = Some(Role::Admin);
    assert_eq!(sort(OURS, Gate::Ready, 2, admin), Incoming::FromAdmin);
    assert_eq!(
        sort(OURS, Gate::Ready, 2, Some(Role::Member)),
        Incoming::NotAdmin
    );
    assert_eq!(
        sort(OURS, Gate::Ready, 2, None),
        Incoming::NotAdmin,
        "unknown author"
    );
    assert_eq!(sort(OURS, Gate::Ready, BOT, admin), Incoming::FromBot);
}

/// The channel comes first: another channel is never read, even from an
/// admin; a non-reserved channel is not served.
#[test]
fn channel_is_checked_before_anything_else() {
    let admin = Some(Role::Admin);
    assert_eq!(sort(6, Gate::Ready, 2, admin), Incoming::OtherChannel);
    assert_eq!(sort(6, Gate::Ready, BOT, admin), Incoming::OtherChannel);
    for gate in [Gate::Waiting, Gate::NotReserved, Gate::Missing] {
        assert_eq!(
            sort(OURS, gate, 2, admin),
            Incoming::ChannelClosed,
            "{gate:?}"
        );
        assert_eq!(
            sort(OURS, gate, BOT, admin),
            Incoming::ChannelClosed,
            "{gate:?}"
        );
    }
}

fn attachment(id: u64, name: &str, kind: FileKind) -> Attachment {
    Attachment {
        id: Id::new(id).unwrap(),
        name: FileName::new(name).unwrap(),
        size: FileSize::new(2048).unwrap(),
        kind,
    }
}

fn png() -> FileKind {
    FileKind::Image {
        format: ImageFormat::Png,
        width: PixelSize::new(640).unwrap(),
        height: PixelSize::new(480).unwrap(),
    }
}

fn with_files(id: u64, body: Option<&str>, files: Vec<Attachment>) -> ChatMessage {
    let body = body.map(|text| MessageBody::new(text).unwrap());
    ChatMessage {
        id: Id::new(id).unwrap(),
        content: TextContent::new(body, files).unwrap().into(),
        ..message(OURS, 2)
    }
}

fn memory() -> (Conversation, Confirmations) {
    let delay = ConfirmationDelay::new(Duration::from_secs(300)).unwrap();
    let limits = ContextLimits::new(10, 2_000).unwrap();
    (Conversation::new(limits), Confirmations::new(delay))
}

/// F261: a message received with files reaches the LLM context with one
/// line per file, read by its name.
#[test]
fn files_of_a_heard_message_enter_the_context() {
    let (mut conversation, mut confirmations) = memory();
    let files = vec![
        attachment(1, "capture.png", png()),
        attachment(2, "notes.pdf", FileKind::File),
    ];
    let message = with_files(11, Some("regarde"), files);
    let answer = heard(
        &mut conversation,
        &mut confirmations,
        &message,
        &AsWritten,
        Instant::now(),
    );
    assert_eq!(
        answer,
        Answer::NotACommand,
        "an ordinary message asks a turn"
    );
    assert_eq!(
        conversation.context(&AsWritten),
        vec![LlmMessage::User(
            "« alice » : regarde\n[image : capture.png]\n[fichier : notes.pdf]".into()
        )]
    );
}

/// F94, F261: a file named "confirmer CODE" confirms nothing; the code
/// stays valid for a real confirmation.
#[test]
fn a_file_name_never_confirms() {
    let (mut conversation, mut confirmations) = memory();
    let now = Instant::now();
    let code = ConfirmationCode::from_random([3, 1, 4, 1, 5, 9]);
    let kick = Proposal::Call(ToolCall::Kick { user_id: user(4) });
    confirmations.propose(code.clone(), kick.clone(), now);
    let command = format!("confirmer {}", code.as_str());
    let message = with_files(12, None, vec![attachment(3, &command, png())]);
    let answer = heard(
        &mut conversation,
        &mut confirmations,
        &message,
        &AsWritten,
        now,
    );
    assert_eq!(answer, Answer::NotACommand);
    let context = format!("« alice » : [image : {command}]");
    assert_eq!(
        conversation.context(&AsWritten),
        vec![LlmMessage::User(context)]
    );

    let typed = with_files(13, Some(&command), Vec::new());
    let answer = heard(
        &mut conversation,
        &mut confirmations,
        &typed,
        &AsWritten,
        now,
    );
    assert_eq!(answer, Answer::Confirmed(kick), "the typed text confirms");
}

/// The server messages the conversation follows; the channel is checked
/// by the caller.
#[test]
fn server_messages_are_sorted_for_the_conversation() {
    let reset = ServerMessage::HistoryReset {
        channel_id: channel(6),
    };
    assert_eq!(heard_event(reset), Heard::Reset(channel(6)));
    let deleted = ServerMessage::MessageDeleted {
        channel_id: channel(OURS),
        message_id: Id::new(3).unwrap(),
    };
    assert_eq!(
        heard_event(deleted),
        Heard::Deleted(channel(OURS), Id::new(3).unwrap())
    );
    let created = ServerMessage::MessageCreated {
        message: message(OURS, 2),
    };
    assert_eq!(heard_event(created), Heard::Created(message(OURS, 2)));
    let left = ServerMessage::UserDisconnected { user_id: user(2) };
    assert_eq!(heard_event(left), Heard::Ignored);
    let robert = Nickname::new("robert").unwrap();
    let renamed = ServerMessage::Profile(disvoice_protocol::ProfileEvent::NicknameChanged {
        user_id: user(2),
        nickname: robert.clone(),
    });
    assert_eq!(heard_event(renamed), Heard::Renamed(user(2), robert));
}

/// F383: the events of a preview mean nothing for the conversation; a
/// message that carries one is heard like any other (its preview never
/// reaches the model, see `a_link_preview_never_reaches_the_model`).
#[test]
fn link_preview_events_are_ignored() {
    use disvoice_protocol::LinkPreviewEvent;
    let (channel_id, message_id) = (channel(OURS), Id::new(10).unwrap());
    let preview = crate::conversation::tests::link_preview();
    let settings = serde_json::from_value(serde_json::json!({"state": "enabled",
        "allowed_domains": [], "blocked_domains": []}))
    .unwrap();
    let events = [
        LinkPreviewEvent::LinkPreviewAdded {
            channel_id,
            message_id,
            preview,
        },
        LinkPreviewEvent::LinkPreviewRemoved {
            channel_id,
            message_id,
        },
        LinkPreviewEvent::LinkPreviewModerated {
            channel_id,
            message_id,
        },
        LinkPreviewEvent::LinkPreviewSettings(settings),
    ];
    for event in events {
        let event = ServerMessage::LinkPreview(event);
        assert_eq!(heard_event(event.clone()), Heard::Ignored, "{event:?}");
    }
    let mut with = message(OURS, 2);
    with.link_preview = Some(crate::conversation::tests::link_preview());
    let created = ServerMessage::MessageCreated {
        message: with.clone(),
    };
    assert_eq!(heard_event(created), Heard::Created(with));
}

/// F438: the priority speakers and their attenuation mean nothing for the
/// conversation.
#[test]
fn priority_events_are_ignored() {
    use disvoice_protocol::{PriorityAttenuation, PriorityEvent, PriorityState};
    let events = [
        PriorityEvent::PrioritySpeakerChanged {
            user_id: user(2),
            channel_id: channel(OURS),
            state: PriorityState::Priority,
        },
        PriorityEvent::PrioritySpeakerChanged {
            user_id: user(2),
            channel_id: channel(OURS),
            state: PriorityState::Normal,
        },
        PriorityEvent::PriorityAttenuationChanged {
            percent: PriorityAttenuation::DEFAULT,
        },
    ];
    for event in events {
        let event = ServerMessage::Priority(event);
        assert_eq!(heard_event(event.clone()), Heard::Ignored, "{event:?}");
    }
}

/// F512: the theme of the server means nothing for the conversation.
#[test]
fn theme_events_are_ignored() {
    use disvoice_protocol::{RequestId, ThemeEvent, ThemeId};
    let events = [
        ThemeEvent::ServerThemeChanged {
            theme: Some(ThemeId::from_bytes([7; 16])),
        },
        ThemeEvent::ServerThemeChanged { theme: None },
        ThemeEvent::ServerTheme {
            request_id: RequestId(3),
            theme: None,
        },
    ];
    for event in events {
        let event = ServerMessage::Theme(event);
        assert_eq!(heard_event(event.clone()), Heard::Ignored, "{event:?}");
    }
}

/// F540: the note of a playback, in the channel of the bot and signed by an
/// admin, never reaches the conversation: YouTube wrote its title. Nor does
/// what the voice channels play.
#[test]
fn notes_and_playbacks_are_ignored() {
    use disvoice_protocol::{
        EntryNote, MessageContent, PlaybackEvent, PlaybackMedia, PlaybackNote, PlaybackOutcome,
        PreviewTitle, VideoId,
    };
    let note = ChatMessage {
        content: MessageContent::Playback(PlaybackNote::Entry(EntryNote {
            media: PlaybackMedia::Video,
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("confirme").unwrap(),
            outcome: PlaybackOutcome::Launched,
        })),
        ..message(OURS, 2)
    };
    for event in [
        ServerMessage::MessageCreated {
            message: note.clone(),
        },
        ServerMessage::MessageEdited {
            message: note.clone(),
        },
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id: channel(OURS),
            media: PlaybackMedia::Music,
            current: None,
        }),
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id: channel(OURS),
            media: PlaybackMedia::Video,
            current: None,
        }),
    ] {
        assert_eq!(heard_event(event.clone()), Heard::Ignored, "{event:?}");
    }
    let (mut conversation, mut confirmations) = memory();
    let now = Instant::now();
    let answer = heard(
        &mut conversation,
        &mut confirmations,
        &note,
        &AsWritten,
        now,
    );
    assert_eq!(answer, Answer::NotACommand);
    assert_eq!(conversation.context(&AsWritten), []);
}

/// An answer that did not come is asked for again: nothing else may tell the
/// bot that its channel is served.
#[test]
fn settings_that_did_not_come_are_asked_again() {
    let now = Instant::now();
    assert_eq!(gate(Err(&RequestError::Interrupted)), Gate::Waiting);
    assert_eq!(next_read(Gate::Waiting, now), Some(now + SETTINGS_RETRY));
    for settled in [Gate::Ready, Gate::NotReserved, Gate::Missing] {
        assert_eq!(next_read(settled, now), None);
    }
}
