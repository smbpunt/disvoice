//! Interface-side mentions: autocompletion on typing `@` (F113),
//! highlighting (F112), highlight, pill distinct from the unread
//! counter and sound, subject to "Interface sounds" (F115).

use disvoice_protocol::{
    ClientMessage, MentionSet, MentionedUsers, MessageBody, Nickname, OnlineUser, Role,
    ServerMessage,
};

use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, message, user};
use crate::app::command::Command;
use crate::app::intent::{Field, Intent};
use crate::app::view::{ComposerView, Look, MessageView};
use crate::audio::CueKind;
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);
/// Third user, with a nickname containing a space.
const JEAN: u64 = 3;

/// Displayed server, with "Jean Pierre" online in addition to bob.
fn harness(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.message(
        SERVER,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: user(JEAN),
                nickname: Nickname::new("Jean Pierre").unwrap(),
                role: Role::Member,
                status: disvoice_protocol::Status::Online,
                avatar: None,
            },
        },
    );
    harness
}

fn composer(harness: &Harness) -> ComposerView {
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
        .composer
}

/// Nicknames proposed and place of the chosen one.
fn proposed(harness: &Harness) -> (Vec<String>, Option<usize>) {
    let suggestions = composer(harness).suggestions;
    let selected = suggestions.iter().position(|item| item.selected);
    let labels = suggestions.into_iter().map(|item| item.label).collect();
    (labels, selected)
}

fn type_draft(harness: &mut Harness, text: &str) {
    harness.intent(Intent::Edit(Field::Composer, text.to_owned()));
}

fn sent(commands: &[Command]) -> bool {
    commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::SendMessage { .. },
                ..
            }
        )
    })
}

/// Message from bob in `channel_id` that mentions `mentions`.
fn mentioning(id: u64, channel_id: u64, body: &str, mentions: MentionSet) -> ServerMessage {
    let mut message = message(id, channel_id, BOB);
    message.content = disvoice_protocol::MessageContent::text(MessageBody::new(body).unwrap());
    message.mentions = mentions;
    ServerMessage::MessageCreated { message }
}

fn users(ids: &[u64]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.iter().map(|id| user(*id)).collect()).unwrap(),
    }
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

/// F113: `@` proposes the others' nicknames, filtered as one types; the
/// arrows cycle; Enter validates without sending, then sends.
#[test]
fn typing_at_proposes_nicknames_and_enter_picks_one() {
    let mut harness = harness(Role::Member);
    type_draft(&mut harness, "salut @");
    assert_eq!(
        proposed(&harness),
        (vec!["@bob".into(), "@Jean Pierre".into()], Some(0))
    );
    harness.intent(Intent::ArrowDown(Field::Composer));
    assert_eq!(proposed(&harness).1, Some(1));
    harness.intent(Intent::ArrowDown(Field::Composer));
    assert_eq!(proposed(&harness).1, Some(0));
    harness.intent(Intent::ArrowUp(Field::Composer));
    assert_eq!(proposed(&harness).1, Some(1));
    type_draft(&mut harness, "salut @B");
    assert_eq!(proposed(&harness), (vec!["@bob".into()], Some(0)));
    let commands = harness.intent(Intent::Submit(Field::Composer));
    assert!(
        !sent(&commands),
        "Enter validates the nickname, without sending"
    );
    let draft = composer(&harness).draft;
    assert_eq!(draft.text, "salut @bob ");
    assert!(proposed(&harness).0.is_empty());
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}

/// F113: a nickname with spaces is filtered word by word, and Tab validates.
#[test]
fn tab_completes_a_nickname_with_spaces() {
    let mut harness = harness(Role::Member);
    type_draft(&mut harness, "@jean p");
    assert_eq!(proposed(&harness).0, ["@Jean Pierre"]);
    harness.intent(Intent::FocusNext(Field::Composer));
    assert_eq!(composer(&harness).draft.text, "@Jean Pierre ");
    // Un clic choisit aussi.
    type_draft(&mut harness, "@Jean Pierre et @");
    harness.intent(Intent::PickSuggestion(0));
    assert_eq!(composer(&harness).draft.text, "@Jean Pierre et @bob ");
}

/// F113: a chosen nickname that starts another ("Jean" and "Jean
/// Pierre") does not reopen the list: the next Enter sends.
#[test]
fn a_picked_prefix_nickname_does_not_reopen_the_list() {
    let mut harness = harness(Role::Member);
    harness.message(
        SERVER,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: user(4),
                nickname: Nickname::new("Jean").unwrap(),
                role: Role::Member,
                status: disvoice_protocol::Status::Online,
                avatar: None,
            },
        },
    );
    type_draft(&mut harness, "@jea");
    assert_eq!(proposed(&harness).0, ["@Jean", "@Jean Pierre"]);
    harness.intent(Intent::Submit(Field::Composer));
    assert_eq!(composer(&harness).draft.text, "@Jean ");
    assert!(proposed(&harness).0.is_empty());
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}

/// F113: Esc closes the list without touching the draft; Enter then sends
/// the text as is. The next keystroke reopens it.
#[test]
fn escape_closes_the_list() {
    let mut harness = harness(Role::Member);
    type_draft(&mut harness, "@bo");
    harness.intent(Intent::Cancel);
    assert!(proposed(&harness).0.is_empty());
    assert_eq!(composer(&harness).draft.text, "@bo");
    harness.intent(Intent::ArrowDown(Field::Composer));
    type_draft(&mut harness, "@b");
    assert_eq!(proposed(&harness).0, ["@bob"]);
    harness.intent(Intent::Cancel);
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
    // Without a match, no list: Enter sends.
    type_draft(&mut harness, "@zoé");
    assert!(proposed(&harness).0.is_empty());
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}

/// F114: `@all` is only proposed to an admin; oneself never.
#[test]
fn everyone_is_proposed_to_admins_only() {
    let mut member = harness(Role::Member);
    type_draft(&mut member, "@");
    let (names, _) = proposed(&member);
    assert!(!names.contains(&"@tous".to_owned()));
    assert!(!names.contains(&"@alice".to_owned()));
    let mut admin = harness(Role::Admin);
    type_draft(&mut admin, "@t");
    assert_eq!(proposed(&admin).0, ["@tous"]);
}

fn shown_message(harness: &Harness, id: u64) -> MessageView {
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
        .messages
        .iter()
        .find(|message| message.id.get() == id)
        .cloned()
        .expect("displayed message")
}

/// F112, F115: a message that mentions me is highlighted and its mention
/// emphasized; a message that mentions someone else is not.
#[test]
fn a_message_that_mentions_me_is_highlighted() {
    let mut harness = harness(Role::Member);
    harness.message(
        SERVER,
        mentioning(20, ANNONCES, "coucou @alice !", users(&[ME])),
    );
    harness.message(
        SERVER,
        mentioning(21, ANNONCES, "@Jean Pierre tu viens ?", users(&[JEAN])),
    );
    let mine = shown_message(&harness, 20);
    assert!(mine.mentions_me);
    let parts: Vec<(&str, bool)> = mine
        .text
        .runs()
        .map(|run| (run.text.as_str(), matches!(run.look, Look::Mention(_))))
        .collect();
    assert_eq!(parts, [("coucou ", false), ("@alice", true), (" !", false)]);
    let other = shown_message(&harness, 21);
    assert!(!other.mentions_me);
    let first = other.text.runs().next().expect("premier morceau");
    assert!(matches!(first.look, Look::Mention(_)));
    assert_eq!(first.text, "@Jean Pierre");
}

/// F115: the mention pill, on the channel and on the server, is
/// distinct from the unread counter.
#[test]
fn mention_badge_is_distinct_from_the_unread_counter() {
    let mut harness = harness(Role::Member);
    let item = |harness: &Harness| {
        let channel = harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .find(|channel| channel.id.get() == DISCUSSION)
            .expect("discussion");
        let server = harness.view().servers.remove(0);
        (
            channel.unread,
            channel.mentions,
            server.unread,
            server.mentions,
        )
    };
    assert_eq!(
        item(&harness),
        (Some("2".into()), None, Some("2".into()), None)
    );
    harness.message(SERVER, mentioning(30, DISCUSSION, "@alice", users(&[ME])));
    harness.message(SERVER, mentioning(31, DISCUSSION, "rien", users(&[])));
    assert_eq!(
        item(&harness),
        (
            Some("4".into()),
            Some("1".into()),
            Some("4".into()),
            Some("1".into())
        )
    );
    // Read by displaying it: both clear.
    harness.intent(Intent::SelectChannel(super::channel(DISCUSSION)));
    assert_eq!(item(&harness), (None, None, None, None));
}

/// F115: a short sound for a message that mentions me, `@all` included,
/// never for one's own; subject to "Interface sounds".
#[test]
fn the_mention_cue_follows_the_interface_sounds_setting() {
    let mut harness = harness(Role::Admin);
    let to_me = harness.message(SERVER, mentioning(40, ANNONCES, "@alice", users(&[ME])));
    assert_eq!(cues(&to_me), [CueKind::Mention]);
    let everyone = harness.message(
        SERVER,
        mentioning(41, DISCUSSION, "@tous", MentionSet::Everyone),
    );
    assert_eq!(cues(&everyone), [CueKind::Mention]);
    let other = harness.message(SERVER, mentioning(42, ANNONCES, "@bob", users(&[BOB])));
    assert!(cues(&other).is_empty());
    let mut own = message(43, ANNONCES, ME);
    own.mentions = MentionSet::Everyone;
    let own = harness.message(SERVER, ServerMessage::MessageCreated { message: own });
    assert!(cues(&own).is_empty());
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ToggleCues);
    harness.intent(Intent::Cancel);
    let muted = harness.message(SERVER, mentioning(44, ANNONCES, "@alice", users(&[ME])));
    assert!(cues(&muted).is_empty());
}

/// F113: editing a message "salut @bob" does not open the list; the
/// first Enter saves the edit.
#[test]
fn editing_a_message_with_a_mention_saves_on_enter() {
    let mut harness = harness(Role::Member);
    let mut own = message(50, ANNONCES, ME);
    own.content = disvoice_protocol::MessageContent::text(MessageBody::new("salut @bob").unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: own });
    harness.intent(Intent::StartEdit(super::message_id(50)));
    assert_eq!(composer(&harness).draft.text, "salut @bob");
    assert!(proposed(&harness).0.is_empty());
    let commands = harness.intent(Intent::Submit(Field::Composer));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Request {
            message: ClientMessage::EditMessage { .. },
            ..
        }
    )));
}

/// F113: with "bob" and "bob le bricoleur", "@bob le" is already a
/// complete mention: no list, Enter sends as is. "@bob"
/// offers both.
#[test]
fn a_complete_mention_is_sent_as_typed() {
    let mut harness = harness(Role::Member);
    harness.message(
        SERVER,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: user(5),
                nickname: Nickname::new("bob le bricoleur").unwrap(),
                role: Role::Member,
                status: disvoice_protocol::Status::Online,
                avatar: None,
            },
        },
    );
    type_draft(&mut harness, "@bob");
    assert_eq!(proposed(&harness).0, ["@bob", "@bob le bricoleur"]);
    type_draft(&mut harness, "@bob le");
    assert!(proposed(&harness).0.is_empty());
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}

/// F113: the current mention is the one before the cursor reported by
/// the interface; cursor at the start, Enter sends; in the mention,
/// Enter completes there, the rest is kept and the cursor precedes it.
#[test]
fn the_caret_decides_which_mention_is_completed() {
    let mut harness = harness(Role::Member);
    type_draft(&mut harness, "@bo et toi");
    assert!(proposed(&harness).0.is_empty());
    harness.intent(Intent::Caret(Field::Composer, 3));
    assert_eq!(proposed(&harness).0, ["@bob"]);
    assert!(!sent(&harness.intent(Intent::Submit(Field::Composer))));
    let draft = composer(&harness).draft;
    assert_eq!(draft.text, "@bob et toi");
    assert_eq!(draft.cursor, Some(5));
    type_draft(&mut harness, "salut @bo");
    harness.intent(Intent::Caret(Field::Composer, 0));
    assert!(proposed(&harness).0.is_empty());
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}

/// Up and down are bound in all fields: list closed, they
/// do nothing (no command, text and revision intact); a single-line field
/// has no other use for these keys.
#[test]
fn arrows_do_nothing_without_a_list() {
    let mut harness = harness(Role::Member);
    type_draft(&mut harness, "salut");
    let before = composer(&harness).draft;
    for arrow in [
        Intent::ArrowUp(Field::Composer),
        Intent::ArrowDown(Field::Composer),
    ] {
        assert!(harness.intent(arrow).is_empty());
    }
    assert_eq!(composer(&harness).draft, before);
    harness.intent(Intent::OpenAddServer);
    assert!(harness.intent(Intent::ArrowDown(Field::Host)).is_empty());
    harness.intent(Intent::Cancel);
    assert!(sent(&harness.intent(Intent::Submit(Field::Composer))));
}
