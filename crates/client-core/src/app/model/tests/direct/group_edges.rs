//! Groups at their edges (F318 to F320, F323): the excerpt of the list,
//! the server's refusals, a name taken away, a group closed under its
//! windows, a resynchronization.

use disvoice_protocol::{ConversationChange, DirectEvent, ErrorCode, Role, ServerMessage, UserId};

use super::super::{BOB, Harness, ME, welcome};
use super::groups::{GROUP, in_group, our_group, trio};
use super::{SERVER, answer, page, place, section};
use crate::app::command::{Asked, Purpose};
use crate::app::intent::{DirectIntent, Field, Intent};
use crate::app::view::ModalView;
use crate::servers::{RequestError, ServerEventKind};
use crate::state::ServerState;
use crate::state::conversations::fixtures::{said, update_of};

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn updated(harness: &mut Harness, name: Option<&str>, change: ConversationChange) {
    let update = update_of(&our_group(ME), trio(), (user(ME), name), change);
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
    );
}

/// Every discreet line of the displayed group, wherever it stands.
fn lines(harness: &Harness) -> Vec<String> {
    let view = harness.server_view();
    let Some(chat) = view.chat() else {
        return Vec::new();
    };
    let under = chat
        .messages
        .iter()
        .flat_map(|message| message.notices.clone());
    chat.notices.iter().cloned().chain(under).collect()
}

/// F323, F333: in a group, another's last message is preceded by their
/// nickname of the moment; mine by « Vous : ».
#[test]
fn a_group_excerpt_names_its_author() {
    let mut harness = in_group(ME);
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(90, GROUP, (BOB, "bob"), 3_000),
        },
    );
    harness.message(
        SERVER,
        ServerMessage::Profile(disvoice_protocol::ProfileEvent::NicknameChanged {
            user_id: user(BOB),
            nickname: disvoice_protocol::Nickname::new("robert").unwrap(),
        }),
    );
    let excerpt: Vec<String> = section(&harness).rows[0]
        .excerpt
        .iter()
        .map(|part| part.text.clone())
        .collect();
    assert_eq!(excerpt, ["robert : ", "message 90"]);
}

/// F318: a refusal of the server is said in the banner; `forbidden` as
/// the manager's rule.
#[test]
fn the_refusals_of_the_server_are_said() {
    let mut harness = in_group(BOB);
    let refused = |harness: &mut Harness, code| {
        harness
            .model
            .request_failed(SERVER, Purpose::Group, &RequestError::Rejected(code));
        harness.view().said().map(str::to_owned).expect("banner")
    };
    let full = refused(&mut harness, ErrorCode::ConversationFull);
    assert!(
        full.contains("Un groupe compte 10 participants au plus."),
        "{full}"
    );
    let forbidden = refused(&mut harness, ErrorCode::Forbidden);
    assert_eq!(
        forbidden,
        "Action réservée à la personne qui gère le groupe."
    );
}

/// F320: a name taken away gives no line; a name given does.
#[test]
fn a_name_taken_away_gives_no_line() {
    let mut harness = in_group(ME);
    updated(&mut harness, Some("Raid"), ConversationChange::Renamed);
    updated(&mut harness, None, ConversationChange::Renamed);
    assert_eq!(lines(&harness), ["Le groupe s'appelle maintenant Raid."]);
}

/// F319: the group closed, its question and its name window go.
#[test]
fn a_closed_group_takes_its_windows_along() {
    let closed = |harness: &mut Harness| {
        harness.message(
            SERVER,
            ServerMessage::Direct(DirectEvent::ConversationClosed {
                channel_id: place(GROUP),
            }),
        );
    };
    let mut harness = in_group(BOB);
    harness.intent(Intent::Direct(DirectIntent::Leave(place(GROUP))));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::LeaveGroup(_))
    ));
    closed(&mut harness);
    assert!(harness.view().modal.is_none());

    let mut harness = in_group(ME);
    harness.intent(Intent::Direct(DirectIntent::Rename(place(GROUP))));
    harness.intent(Intent::Edit(Field::GroupName, "Raid".into()));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::GroupName(_))
    ));
    closed(&mut harness);
    assert!(harness.view().modal.is_none());
}

/// F320: the discreet lines are not kept once the server is read again.
#[test]
fn a_resynchronization_drops_the_discreet_lines() {
    let mut harness = in_group(ME);
    updated(&mut harness, Some("Raid"), ConversationChange::Renamed);
    assert_eq!(lines(&harness).len(), 1);
    let fresh = ServerState::from_welcome(&welcome("Chez nous", Role::Member));
    harness.states.servers.insert(SERVER, fresh);
    harness.event(SERVER, ServerEventKind::Synchronized);
    answer(
        &mut harness,
        Asked::Conversations,
        page(
            vec![our_group(ME)],
            disvoice_protocol::HistoryState::Complete,
        ),
    );
    assert_eq!(harness.model.current(), Some((SERVER, place(GROUP))));
    assert!(lines(&harness).is_empty());
}
