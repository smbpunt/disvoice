//! Message formatting seen by the model (F190 to F202): each
//! formatting, live toggle of the channel setting, spoilers revealed and
//! forgotten, parsing kept with the message, toolbar and shortcuts of
//! the composer (F195, F196).

use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{
    ChannelFormatting, ClientMessage, MessageBody, ServerMessage, SettingValue, SettingsRequest,
    SettingsScope, Timestamp,
};

use super::admin_channels::open_settings;
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, message, message_id};
use crate::app::FormatButton;
use crate::app::command::Command;
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{ComposerView, Look, MessageView, RichBlock, RichText};
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);

/// The eight formattings in a single message.
const ALL: &str =
    "**gras** *italique* ~~barré~~ `code` ||caché||\n```\nbloc\n```\n> cité\n- puce\n1. un";

fn harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness
}

/// Bob writes `body` (message `id`) in "annonces", the displayed channel.
fn post(harness: &mut Harness, id: u64, body: &str) {
    let mut sent = message(id, ANNONCES, BOB);
    sent.content = disvoice_protocol::MessageContent::text(MessageBody::new(body).unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
}

fn shown(harness: &Harness, id: u64) -> MessageView {
    harness
        .server_view()
        .chat()
        .expect("displayed chat")
        .messages
        .iter()
        .find(|message| message.id == message_id(id))
        .cloned()
        .expect("displayed message")
}

/// Formatting setting of "annonces", received as the server does
/// (`layout_changed`, F199); returns the effects.
fn set_formatting(harness: &mut Harness, formatting: ChannelFormatting) -> Vec<Command> {
    let state = harness.states.servers.get(&SERVER).expect("serveur");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.formatting = formatting;
        }
    }
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    )
}

/// Effects that request a channel's history again.
fn reloads(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::FetchHistory { .. }))
}

fn looks(text: &RichText) -> Vec<&Look> {
    text.runs().map(|run| &run.look).collect()
}

fn hidden(text: &RichText) -> usize {
    text.runs()
        .filter(|run| matches!(run.look, Look::Hidden(_)))
        .count()
}

/// F190, F191, F192: the message view carries each formatting.
#[test]
fn every_format_reaches_the_message_view() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let text = shown(&harness, 10).text;
    let looks = looks(&text);
    let emphasis = |wanted: fn(&disvoice_text::Style) -> bool| {
        looks
            .iter()
            .any(|look| matches!(look, Look::Text(style) if wanted(style)))
    };
    assert!(emphasis(|style| style.bold));
    assert!(emphasis(|style| style.italic));
    assert!(emphasis(|style| style.strike));
    assert!(looks.contains(&&Look::Code));
    assert_eq!(hidden(&text), 1);
    let kinds: Vec<&str> = text
        .blocks
        .iter()
        .map(|block| match block {
            RichBlock::Paragraph(_) => "paragraph",
            RichBlock::Code(_) => "code",
            RichBlock::Quote(_) => "quote",
            RichBlock::BulletList(_) => "bullets",
            RichBlock::NumberedList(_) => "numbers",
        })
        .collect();
    assert_eq!(kinds, ["paragraph", "code", "quote", "bullets", "numbers"]);
}

/// F199, F200: disabled, the message is displayed as raw text, markers
/// included; re-enabled, it gets its formatting back, without asking
/// the server for anything.
#[test]
fn the_channel_setting_switches_without_reloading() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let formatted = shown(&harness, 10).text;

    let commands = set_formatting(&mut harness, ChannelFormatting::Disabled);
    assert!(!reloads(&commands), "{commands:?}");
    let raw = shown(&harness, 10).text;
    let [RichBlock::Paragraph(lines)] = raw.blocks.as_slice() else {
        panic!("texte brut attendu : {raw:?}");
    };
    let joined: Vec<String> = lines
        .iter()
        .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(joined.join("\n"), ALL);
    assert_eq!(hidden(&raw), 0);

    let commands = harness.intent(Intent::Edit(Field::Composer, "x".into()));
    assert!(commands.is_empty());
    let commands = set_formatting(&mut harness, ChannelFormatting::Enabled);
    assert!(!reloads(&commands), "{commands:?}");
    assert_eq!(shown(&harness, 10).text, formatted);
}

/// F193: a click reveals one spoiler out of two; changing channel,
/// editing the message and changing the setting mask them again.
#[test]
fn a_revealed_spoiler_is_forgotten() {
    let mut harness = harness();
    post(&mut harness, 10, "||un|| et ||deux||");
    harness.intent(Intent::RevealSpoiler(message_id(10), 1));
    let text = shown(&harness, 10).text;
    assert_eq!(hidden(&text), 1);
    assert!(text.runs().any(|run| run.text == "deux" && run.in_spoiler));

    // Changement de canal, puis retour.
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(hidden(&shown(&harness, 10).text), 2);

    // Edit of the message.
    harness.intent(Intent::RevealSpoiler(message_id(10), 0));
    assert_eq!(hidden(&shown(&harness, 10).text), 1);
    let mut edited = message(10, ANNONCES, BOB);
    edited.content =
        disvoice_protocol::MessageContent::text(MessageBody::new("||un|| et ||trois||").unwrap());
    edited.edited_at = Some(Timestamp(1_795_784_800_000));
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    assert_eq!(hidden(&shown(&harness, 10).text), 2);

    // Setting change, back and forth.
    harness.intent(Intent::RevealSpoiler(message_id(10), 0));
    set_formatting(&mut harness, ChannelFormatting::Disabled);
    set_formatting(&mut harness, ChannelFormatting::Enabled);
    assert_eq!(hidden(&shown(&harness, 10).text), 2);
}

/// The parsing is kept with the message: typing in the composer,
/// which republishes the screen, does not redo it.
#[test]
fn the_analysis_is_kept_with_the_message() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let place = (SERVER, channel(ANNONCES), ChannelFormatting::Enabled);
    let mut posted = message(10, ANNONCES, BOB);
    posted.content = disvoice_protocol::MessageContent::text(MessageBody::new(ALL).unwrap());
    let kept = |harness: &Harness| {
        let kept = harness
            .model
            .bodies
            .shown(place, &posted)
            .expect("kept document");
        Arc::clone(kept.document)
    };
    let before = kept(&harness);
    harness.intent(Intent::Edit(Field::Composer, "frappe".into()));
    post(&mut harness, 11, "autre");
    assert!(Arc::ptr_eq(&before, &kept(&harness)));
}

/// F199: the formatting dropdown of a channel's administration; choosing
/// the other value asks the server for it.
#[test]
fn an_admin_switches_the_channel_formatting() {
    let mut harness = harness();
    harness.intent(Intent::Admin(AdminIntent::Open));
    let row = open_settings(&mut harness, ANNONCES);
    assert_eq!(row.formatting.value, "Activée");
    let mut options = row.formatting.options.iter();
    let other = options.find(|option| option.label == "Désactivée");
    let commands = harness.intent(other.expect("the other value").intent.clone().unwrap());
    let sent = commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::Settings(SettingsRequest::SetSetting {
                    scope: SettingsScope::Channel { channel_id },
                    value: SettingValue::Formatting {
                        formatting: ChannelFormatting::Disabled,
                    },
                    confirmed: None,
                }),
                ..
            } if *channel_id == channel(ANNONCES)
        )
    });
    assert!(sent, "{commands:?}");
}

fn composer(harness: &Harness) -> ComposerView {
    harness
        .server_view()
        .chat()
        .expect("displayed chat")
        .composer
        .clone()
}

/// Published draft: text, selection to restore (anchor, cursor) and
/// revision.
fn draft(harness: &Harness) -> (String, Option<usize>, Option<usize>, u64) {
    let draft = composer(harness).draft;
    (draft.text, draft.anchor, draft.cursor, draft.revision)
}

/// Text of the send or edit request that went out.
fn body_sent(commands: &[Command]) -> Option<&str> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message: ClientMessage::SendMessage { content, .. },
            ..
        } => content.body().map(|body| body.as_str()),
        Command::Request {
            message: ClientMessage::EditMessage { body, .. },
            ..
        } => body.as_ref().map(|body| body.as_str()),
        _ => None,
    })
}

/// F195: the toolbar offers the seven buttons, in order; a button
/// rewrites the draft and the resulting selection (which the interface
/// takes back through the revision); the second click removes. A selection outside
/// the draft does nothing.
#[test]
fn the_toolbar_formats_the_draft() {
    let mut harness = harness();
    let labels: Vec<String> = composer(&harness)
        .toolbar
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(
        labels,
        [
            "Gras", "Italique", "Barré", "Code", "Citation", "Liste", "Spoiler"
        ]
    );
    harness.intent(Intent::Edit(Field::Composer, "un mot".into()));
    let (_, _, _, typed) = draft(&harness);
    harness.intent(Intent::Format(FormatButton::Bold, 3..6));
    let (text, anchor, cursor, revision) = draft(&harness);
    assert_eq!(
        (text.as_str(), anchor, cursor),
        ("un **mot**", Some(5), Some(8))
    );
    assert!(revision > typed);
    harness.intent(Intent::Format(FormatButton::Bold, 5..8));
    let (text, anchor, cursor, _) = draft(&harness);
    assert_eq!(
        (text.as_str(), anchor, cursor),
        ("un mot", Some(3), Some(6))
    );
    // Without a selection: cursor between the markers, without an anchor.
    harness.intent(Intent::Format(FormatButton::Spoiler, 6..6));
    let (text, anchor, cursor, last) = draft(&harness);
    assert_eq!(
        (text.as_str(), anchor, cursor),
        ("un mot||||", None, Some(8))
    );
    // Selection outside the draft: nothing.
    harness.intent(Intent::Format(FormatButton::Bold, 3..99));
    assert_eq!(draft(&harness).3, last);
    // The cursor then reported by the interface replaces the selection.
    harness.intent(Intent::Format(FormatButton::Bold, 0..2));
    assert!(draft(&harness).1.is_some());
    harness.intent(Intent::Caret(Field::Composer, 2));
    assert_eq!(draft(&harness).1, None);
}

/// F200: in a channel without formatting, the toolbar disappears and the
/// buttons as well as the shortcuts do nothing; re-enabled, the toolbar
/// comes back.
#[test]
fn no_toolbar_nor_shortcut_without_formatting() {
    let mut harness = harness();
    set_formatting(&mut harness, ChannelFormatting::Disabled);
    assert!(composer(&harness).toolbar.is_empty());
    harness.intent(Intent::Edit(Field::Composer, "un mot".into()));
    let before = draft(&harness);
    for button in FormatButton::ALL {
        harness.intent(Intent::Format(button, 3..6));
        harness.intent(Intent::Format(button, 6..6));
    }
    assert_eq!(draft(&harness), before);
    set_formatting(&mut harness, ChannelFormatting::Enabled);
    assert_eq!(composer(&harness).toolbar.len(), FormatButton::ALL.len());
}

/// F195, F33: the toolbar works while editing a message, and the
/// edit goes out with the formatting.
#[test]
fn the_toolbar_works_while_editing_a_message() {
    let mut harness = harness();
    let mut own = message(10, ANNONCES, ME);
    own.content = disvoice_protocol::MessageContent::text(MessageBody::new("à revoir").unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: own });
    harness.intent(Intent::StartEdit(message_id(10)));
    let view = composer(&harness);
    assert!(view.editing);
    assert_eq!(view.toolbar.len(), FormatButton::ALL.len());
    harness.intent(Intent::Format(FormatButton::Italic, 0.."à revoir".len()));
    let commands = harness.intent(Intent::SendDraft);
    assert_eq!(body_sent(&commands), Some("*à revoir*"));
}

/// F197: Enter sends the draft, line breaks included (Shift+Enter,
/// on the interface side, only inserts one).
#[test]
fn enter_sends_a_draft_of_several_lines() {
    let mut harness = harness();
    harness.intent(Intent::Edit(Field::Composer, "un\ndeux".into()));
    let commands = harness.intent(Intent::Submit(Field::Composer));
    assert_eq!(body_sent(&commands), Some("un\ndeux"));
}
