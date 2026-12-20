//! Blocking from a card and a composer (F332, F335 to F337, F378): the
//! buttons of a card by state, the composer replaced, the refusals of the
//! server in its words. The state changes only on the server's `ack`.

use disvoice_protocol::{
    ClientMessage, Conversation, ConversationState, DirectAvailability, ErrorCode, FeatureState,
    ServerFeatures, ServerMessage,
};

use super::super::alerts::notice;
use super::super::member_card::{card, open_card, open_with, profile};
use super::super::{BOB, Harness, ME, user};
use super::groups::{GROUP, our_group};
use super::{BOB_PLACE, SERVER, listed, open, section, with_bob};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{DirectIntent, Field, Intent, MemberCardIntent};
use crate::app::view::EntryClosedView;
use crate::servers::RequestError;
use crate::state::DirectChoice;
use crate::state::conversations::fixtures::said;

/// The request of a choice among `commands`.
pub(super) fn chosen(commands: &[Command]) -> Option<DirectChoice> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            purpose: Purpose::Choice(choice),
            message: ClientMessage::Direct(request),
            ..
        } => {
            assert_eq!(*request, choice.request());
            Some(*choice)
        }
        _ => None,
    })
}

/// The server's answer to `choice`, then its local effects.
pub(super) fn answered(
    harness: &mut Harness,
    choice: DirectChoice,
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let commands =
        harness
            .model
            .request_answered(SERVER, Purpose::Choice(choice), result, &harness.states);
    harness.apply_local(&commands);
    commands
}

/// Our direct message, in `state`.
fn bob_in(state: ConversationState) -> Conversation {
    let mut parts = with_bob(2_000, false).into_parts();
    parts.state = state;
    Conversation::new(parts).unwrap()
}

/// What replaces the composer of the displayed place.
fn closed(harness: &Harness) -> Option<EntryClosedView> {
    harness
        .server_view()
        .chat()
        .and_then(|chat| chat.closed.clone())
}

/// F378, F332, F339: « Envoyer un message privé » is active for a
/// member who accepts, greyed with its reason for one who refuses or is
/// banned, and a click on it greyed sends nothing.
#[test]
fn the_direct_button_follows_the_servers_answer() {
    let mut harness = listed(Vec::new());
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let open = card(&harness).direct.expect("button");
    assert_eq!(open.label, "Envoyer un message privé");
    assert_eq!(
        open.intent,
        Some(Intent::MemberCard(MemberCardIntent::SendDirect))
    );
    assert_eq!(open.why, None);
    for (direct, why) in [
        (
            DirectAvailability::Refused,
            "bob n'accepte pas les messages privés.",
        ),
        (
            DirectAvailability::Banned,
            "Vous ne pouvez plus écrire à bob.",
        ),
    ] {
        harness.intent(Intent::MemberCard(MemberCardIntent::Close));
        open_with(&mut harness, BOB, profile_with(direct));
        let greyed = card(&harness).direct.expect("button");
        assert_eq!(greyed.intent, None);
        assert_eq!(greyed.why.as_deref(), Some(why));
        let commands = harness.intent(Intent::MemberCard(MemberCardIntent::SendDirect));
        assert!(commands.is_empty(), "nothing sent");
        assert!(harness.model.card().is_some(), "the card stays");
    }
}

fn profile_with(direct: DirectAvailability) -> disvoice_protocol::Profile {
    disvoice_protocol::Profile {
        direct,
        ..profile(BOB, "bob")
    }
}

/// F335, F378: « Bloquer » on another's card asks the server and changes
/// nothing before its `ack`; then « Débloquer », which unblocks the same
/// way. My own card has neither.
#[test]
fn the_card_blocks_then_unblocks_on_the_servers_ack() {
    let mut harness = listed(Vec::new());
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let block = card(&harness).block.expect("block button");
    assert_eq!(block.label, "Bloquer");
    let choice = chosen(&harness.intent(block.intent)).expect("block_user");
    assert_eq!(choice, DirectChoice::Block(user(BOB)));
    assert_eq!(card(&harness).block.unwrap().label, "Bloquer", "not yet");
    answered(&mut harness, choice, Ok(()));
    let unblock = card(&harness).block.expect("unblock button");
    assert_eq!(unblock.label, "Débloquer");
    let choice = chosen(&harness.intent(unblock.intent)).expect("unblock_user");
    assert_eq!(choice, DirectChoice::Unblock(user(BOB)));
    answered(&mut harness, choice, Ok(()));
    assert_eq!(card(&harness).block.unwrap().label, "Bloquer");

    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    harness.intent(open_card(ME));
    let mine = card(&harness);
    assert_eq!((mine.block, mine.direct), (None, None));
    let me = Intent::Direct(DirectIntent::Block(SERVER, user(ME)));
    assert!(chosen(&harness.intent(me)).is_none(), "never myself");
}

/// F335: a refused block is said in the server's words and changes
/// nothing: « Vous avez déjà bloqué 100 membres. ».
#[test]
fn the_hundred_and_first_block_is_refused_in_words() {
    let mut harness = listed(Vec::new());
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let block = card(&harness).block.unwrap().intent;
    let choice = chosen(&harness.intent(block)).unwrap();
    let full = RequestError::Rejected(ErrorCode::BlockLimitReached);
    let commands = answered(&mut harness, choice, Err(full));
    assert!(commands.is_empty());
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Vous avez déjà bloqué 100 membres.")
    );
    assert_eq!(card(&harness).block.unwrap().label, "Bloquer");
}

/// F340, F378: direct messages disabled, the card has no « Envoyer un
/// message privé »; « Bloquer » stays.
#[test]
fn disabled_direct_messages_take_the_card_button_away() {
    let mut harness = listed(Vec::new());
    harness.message(
        SERVER,
        ServerMessage::Direct(disvoice_protocol::DirectEvent::ServerFeaturesChanged {
            features: ServerFeatures {
                direct_messages: FeatureState::Disabled,
                ..ServerFeatures::default()
            },
        }),
    );
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let shown = card(&harness);
    assert_eq!(shown.direct, None);
    assert!(shown.block.is_some());
}

/// F336: our direct message with a member I blocked shows « Vous avez
/// bloqué bob. » and « Débloquer » in place of the composer, which sends
/// nothing; unblocked, the composer is back.
#[test]
fn the_composer_is_replaced_after_my_block() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    assert_eq!(closed(&harness), None, "open");
    answered(&mut harness, DirectChoice::Block(user(BOB)), Ok(()));
    let shown = closed(&harness).expect("replaced");
    assert_eq!(shown.text, "Vous avez bloqué bob.");
    let unblock = shown.unblock.expect("Débloquer");
    assert_eq!(unblock.label, "Débloquer");
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    assert!(harness.intent(Intent::SendDraft).is_empty(), "nothing sent");
    let dropped = vec![crate::app::intent::Attachable::Path("photo.png".into())];
    let drop = Intent::Files(crate::app::intent::FilesIntent::Attach(dropped));
    assert!(harness.intent(drop).is_empty(), "no file joins it");
    let choice = chosen(&harness.intent(unblock.intent)).unwrap();
    answered(&mut harness, choice, Ok(()));
    assert_eq!(closed(&harness), None);
}

/// F332: our direct message read-only, as the server says it when bob
/// is banned: « Vous ne pouvez plus écrire à bob. », nothing to click.
#[test]
fn a_banned_member_leaves_a_read_only_composer() {
    let mut harness = listed(vec![bob_in(ConversationState::ReadOnly)]);
    open(&mut harness, BOB_PLACE);
    let shown = closed(&harness).expect("replaced");
    assert_eq!(shown.text, "Vous ne pouvez plus écrire à bob.");
    assert_eq!(shown.unblock, None);
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    assert!(harness.intent(Intent::SendDraft).is_empty());
}

/// F339: our direct message refused, as the server says it while bob
/// refuses direct messages: « bob n'accepte pas les messages privés. »,
/// nothing to click, nothing sent; the composer comes back live when the
/// server says it is open again.
#[test]
fn a_refusal_replaces_the_composer_until_it_is_lifted() {
    let mut harness = listed(vec![bob_in(ConversationState::Refused)]);
    open(&mut harness, BOB_PLACE);
    let shown = closed(&harness).expect("replaced");
    assert_eq!(shown.text, "bob n'accepte pas les messages privés.");
    assert_eq!(shown.unblock, None);
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    assert!(harness.intent(Intent::SendDraft).is_empty());
    let open_again = with_bob(2_000, false);
    let parts = open_again.parts();
    let update =
        disvoice_protocol::ConversationUpdate::new(disvoice_protocol::ConversationUpdateParts {
            channel_id: parts.channel_id,
            name: None,
            manager: None,
            participants: parts.participants.clone(),
            state: ConversationState::Open,
            change: disvoice_protocol::ConversationChange::StateChanged,
        })
        .unwrap();
    harness.message(
        SERVER,
        ServerMessage::Direct(disvoice_protocol::DirectEvent::ConversationUpdated(update)),
    );
    assert_eq!(closed(&harness), None);
    assert!(!harness.intent(Intent::SendDraft).is_empty());
}

/// F336: a message refused with `direct_unavailable` says « MP
/// impossible. », without any other detail; so does a conversation the
/// server refuses to open. F318: the limit of groups in its words.
#[test]
fn refusals_are_said_in_the_specified_words() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let unavailable = RequestError::Rejected(ErrorCode::DirectUnavailable);
    harness.model.request_answered(
        SERVER,
        Purpose::Send(
            disvoice_protocol::ChannelId::new(BOB_PLACE).unwrap(),
            disvoice_protocol::MessageBody::new("salut").unwrap(),
        ),
        Err(unavailable.clone()),
        &harness.states,
    );
    assert_eq!(notice(&harness).as_deref(), Some("MP impossible."));
    harness.model.reply_arrived(
        SERVER,
        (crate::app::command::Asked::CreateGroup, Err(full_groups())),
        &harness.states,
    );
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Limite de 100 groupes atteinte.")
    );
    harness.model.reply_arrived(
        SERVER,
        (crate::app::command::Asked::OpenDirect, Err(unavailable)),
        &harness.states,
    );
    assert_eq!(notice(&harness).as_deref(), Some("MP impossible."));
}

fn full_groups() -> RequestError {
    RequestError::Rejected(ErrorCode::ConversationLimitReached)
}

/// F337: a message of a member I blocked, in our group, adds no unread
/// to its row; another's does.
#[test]
fn a_blocked_members_message_leaves_the_group_unread() {
    let mut harness = listed(vec![our_group(ME)]);
    answered(&mut harness, DirectChoice::Block(user(BOB)), Ok(()));
    let unread = |harness: &Harness| section(harness).rows[0].unread.clone();
    let created = |message| ServerMessage::MessageCreated { message };
    harness.message(SERVER, created(said(90, GROUP, (BOB, "bob"), 3_000)));
    assert_eq!(unread(&harness), None);
    harness.message(SERVER, created(said(91, GROUP, (3, "carl"), 3_001)));
    assert_eq!(unread(&harness).as_deref(), Some("1"));
}
