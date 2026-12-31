//! Replies in the chat (F211 to F213, F215): "Reply to
//! {nickname}" band set, cancelled, lost on changing channel or on
//! deletion of the targeted message; send refused; line of the quoted message,
//! its excerpt, its click, "Message deleted"; reply highlighted and sound.

use crate::state::Role;
use disvoice_protocol::{ChatMessage, ClientMessage, ErrorCode, MessageBody, Reply, ServerMessage};

use super::message_menu::offered;
use super::pins::{SERVER, chat, opened, shown};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, ReplyIntent};
use crate::app::view::{ExcerptLook, MessageAction, QuoteView, ReplyBandView};
use crate::audio::CueKind;
use crate::servers::RequestError;

/// Message `id` from `author` in "annonces", which replies to message
/// `cited` from `cited_author`, whose text is `cited_body`.
pub(super) fn reply(
    id: u64,
    author: u64,
    cited: u64,
    cited_author: u64,
    cited_body: &str,
) -> ChatMessage {
    let quoted = message(cited, ANNONCES, cited_author);
    ChatMessage {
        reply: Some(Reply::Available {
            message_id: quoted.id,
            author_id: quoted.author_id,
            author_nickname: quoted.author_nickname,
            content: disvoice_protocol::QuotedContent::text(MessageBody::new(cited_body).unwrap()),
        }),
        ..message(id, ANNONCES, author)
    }
}

pub(super) fn created(harness: &mut Harness, message: ChatMessage) -> Vec<Command> {
    harness.message(SERVER, ServerMessage::MessageCreated { message })
}

fn start(harness: &mut Harness, id: u64) {
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(id))));
}

fn band(harness: &Harness) -> Option<ReplyBandView> {
    chat(harness).composer.reply
}

fn type_draft(harness: &mut Harness, text: &str) {
    harness.intent(Intent::Edit(Field::Composer, text.to_owned()));
}

/// Send requested, with its `reply_to` and the request's purpose.
fn sent(commands: &[Command]) -> Option<(Option<u64>, Purpose)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message: ClientMessage::SendMessage { reply_to, .. },
            purpose,
            ..
        } => Some((reply_to.map(|id| id.get()), purpose.clone())),
        _ => None,
    })
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

fn excerpt_text(quote: &QuoteView) -> String {
    match quote {
        QuoteView::Available { excerpt, .. } => {
            excerpt.iter().map(|part| part.text.as_str()).collect()
        }
        QuoteView::Unavailable => panic!("readable quoted message expected"),
    }
}

/// F211: "Reply" sets the band; its button and Esc cancel it;
/// the message sent afterwards replies to the targeted message, and the band goes.
#[test]
fn the_band_is_set_cancelled_and_sent() {
    let mut harness = opened(Role::Member);
    start(&mut harness, 160);
    let shown_band = band(&harness).expect("bande");
    assert_eq!(shown_band.label, "Réponse à bob");
    assert_eq!(shown_band.cancel_label, "Annuler");
    harness.intent(Intent::Reply(ReplyIntent::Cancel));
    assert_eq!(band(&harness), None);
    start(&mut harness, 160);
    harness.intent(Intent::Cancel);
    assert_eq!(band(&harness), None, "Esc cancels too");
    start(&mut harness, 999);
    assert_eq!(band(&harness), None, "message inconnu");
    start(&mut harness, 160);
    type_draft(&mut harness, "d'accord");
    let commands = harness.intent(Intent::SendDraft);
    assert!(matches!(
        sent(&commands),
        Some((Some(160), Purpose::Reply(_)))
    ));
    assert_eq!(band(&harness), None);
    type_draft(&mut harness, "ensuite");
    let commands = harness.intent(Intent::SendDraft);
    assert!(matches!(sent(&commands), Some((None, Purpose::Send(..)))));
}

/// F211: the band belongs to the channel, it disappears when one
/// changes; the draft, though, is kept.
#[test]
fn changing_channel_drops_the_band() {
    let mut harness = opened(Role::Member);
    start(&mut harness, 160);
    type_draft(&mut harness, "brouillon");
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(band(&harness), None);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(band(&harness), None);
    assert_eq!(chat(&harness).composer.draft.text, "brouillon");
}

/// F211: the targeted message deleted during typing, the band disappears
/// and the draft stays, to go out like an ordinary message.
#[test]
fn a_target_deleted_while_typing_removes_the_band() {
    let mut harness = opened(Role::Member);
    start(&mut harness, 160);
    type_draft(&mut harness, "brouillon");
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(170),
        },
    );
    assert!(band(&harness).is_some(), "un autre message");
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    assert_eq!(band(&harness), None);
    assert_eq!(chat(&harness).composer.draft.text, "brouillon");
    let commands = harness.intent(Intent::SendDraft);
    assert!(matches!(sent(&commands), Some((None, _))));
}

/// F211: send refused because the targeted message no longer exists: the
/// text comes back into the input, without the band, with a notice. Any other
/// failure gives the text back with its band.
#[test]
fn a_refused_reply_gives_the_text_back_without_the_band() {
    let mut harness = opened(Role::Member);
    refused_reply(&mut harness, ErrorCode::NotFound);
    assert_eq!(chat(&harness).composer.draft.text, "trop tard");
    assert_eq!(band(&harness), None);
    assert_eq!(
        harness.view().said(),
        Some("Réponse non envoyée : le message auquel vous répondiez a été supprimé.")
    );
    refused_reply(&mut harness, ErrorCode::Forbidden);
    assert_eq!(chat(&harness).composer.draft.text, "trop tard");
    let notice = harness.view().said().map(str::to_owned).expect("avis");
    assert!(notice.starts_with("Message non envoyé : "), "{notice}");
    let band_label = band(&harness).map(|band| band.label);
    assert_eq!(band_label.as_deref(), Some("Réponse à bob"));
    let commands = harness.intent(Intent::SendDraft);
    assert!(
        matches!(sent(&commands), Some((Some(160), _))),
        "sent again as a reply"
    );
}

/// F211: a failure arriving after a channel change, or after the
/// deletion of the targeted message, does not put a band back.
#[test]
fn a_failed_reply_brings_no_band_elsewhere_or_without_target() {
    let mut harness = opened(Role::Member);
    let purpose = send_reply(&mut harness);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    answer(&mut harness, purpose, RequestError::NotConnected);
    assert_eq!(band(&harness), None);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(band(&harness), None);
    type_draft(&mut harness, "");
    let purpose = send_reply(&mut harness);
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    answer(&mut harness, purpose, RequestError::NotConnected);
    assert_eq!(chat(&harness).composer.draft.text, "trop tard");
    assert_eq!(band(&harness), None);
}

/// Replies to message 160 with "trop tard"; returns the request's
/// purpose.
pub(super) fn send_reply(harness: &mut Harness) -> Purpose {
    start(harness, 160);
    type_draft(harness, "trop tard");
    let commands = harness.intent(Intent::SendDraft);
    sent(&commands).expect("envoi").1
}

pub(super) fn answer(harness: &mut Harness, purpose: Purpose, error: RequestError) {
    let commands = harness
        .model
        .request_answered(SERVER, purpose, Err(error), &harness.states);
    harness.apply_local(&commands);
}

/// Replies to message 160 with "trop tard", which the server refuses with
/// `code`.
fn refused_reply(harness: &mut Harness, code: ErrorCode) {
    let purpose = send_reply(harness);
    answer(harness, purpose, RequestError::Rejected(code));
}

/// F211, F33: during an edit, "Reply" does nothing and the
/// band is hidden; it comes back when the edit ends.
#[test]
fn no_reply_while_editing() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    assert!(offered(&mut harness, 160).contains(&MessageAction::Reply));
    start(&mut harness, 160);
    harness.intent(Intent::StartEdit(message_id(201)));
    assert_eq!(band(&harness), None);
    start(&mut harness, 170);
    assert_eq!(band(&harness), None);
    harness.intent(Intent::Cancel);
    assert_eq!(
        band(&harness).map(|band| band.label),
        Some("Réponse à bob".into())
    );
}

/// F212, F214, F193: the quoted message's line gives its author and a
/// one-line excerpt, spoiler hidden as in the thread (emoji
/// included); a click jumps to the message. A reply to my message is
/// highlighted and rings (F215), the window behind (F344).
#[test]
fn the_quote_shows_an_excerpt_and_jumps() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Desktop(
        crate::app::intent::DesktopIntent::Foreground(false),
    ));
    created(&mut harness, message(201, ANNONCES, ME));
    let commands = created(
        &mut harness,
        reply(202, BOB, 201, ME, "voir **ça**\n||la fin 😀||"),
    );
    assert_eq!(cues(&commands), [CueKind::Mention]);
    let view = shown(&harness, 202);
    assert!(view.mentions_me);
    let Some(QuoteView::Available {
        author,
        excerpt,
        jump,
    }) = view.quote
    else {
        panic!("quoted message line expected");
    };
    assert_eq!(author, "alice");
    let text: String = excerpt.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(text, "voir ça xx xxx x");
    assert!(
        excerpt
            .iter()
            .any(|part| part.look == ExcerptLook::Spoiler && part.text == "xx xxx x")
    );
    assert_eq!(
        jump,
        Intent::JumpToMessage(channel(ANNONCES), message_id(201))
    );
    assert_eq!(shown(&harness, 201).quote, None, "not a reply");
}

/// F212, F213: edited, the quoted message is followed by all the
/// loaded replies; deleted, they say "Message deleted", are no longer
/// clickable and no longer highlighted.
#[test]
fn the_quote_follows_an_edit_then_a_deletion() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    created(&mut harness, reply(202, BOB, 201, ME, "message 201"));
    created(&mut harness, reply(203, BOB, 201, ME, "message 201"));
    let edited = ChatMessage {
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new("texte modifié").unwrap(),
        ),
        ..message(201, ANNONCES, ME)
    };
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    for id in [202, 203] {
        let quote = shown(&harness, id).quote.expect("reply");
        assert_eq!(excerpt_text(&quote), "texte modifié");
    }
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(201),
        },
    );
    for id in [202, 203] {
        let view = shown(&harness, id);
        assert_eq!(view.quote, Some(QuoteView::Unavailable));
        assert!(!view.mentions_me);
    }
}

/// F213: on reload, the server is authoritative; `unavailable`
/// (quoted message deleted or unreadable) is not clickable and not
/// highlighted, does not count and does not ring.
#[test]
fn an_unavailable_quote_is_neither_clickable_nor_highlighted() {
    let mut harness = opened(Role::Member);
    let hidden = ChatMessage {
        reply: Some(Reply::Unavailable),
        ..message(202, ANNONCES, BOB)
    };
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = created(&mut harness, hidden);
    assert!(cues(&commands).is_empty());
    let state = &harness.states.servers[&SERVER];
    assert_eq!(state.unread_replies(channel(ANNONCES)), 0, "not counted");
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    let view = shown(&harness, 202);
    assert_eq!(view.quote, Some(QuoteView::Unavailable));
    assert!(!view.mentions_me);
}

/// F215: one does not notify oneself; a reply to another's message
/// does not notify me either.
#[test]
fn a_reply_to_myself_or_to_someone_else_does_not_notify_me() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    let mine = created(&mut harness, reply(202, ME, 201, ME, "message 201"));
    let other = created(&mut harness, reply(203, BOB, 160, BOB, "message 160"));
    assert!(cues(&mine).is_empty() && cues(&other).is_empty());
    assert!(!shown(&harness, 202).mentions_me);
    assert!(!shown(&harness, 203).mentions_me);
    assert_eq!(
        harness.states.servers[&SERVER].unread_replies(channel(ANNONCES)),
        0
    );
}
