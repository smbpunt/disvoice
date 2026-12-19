//! Groups (F318 to F321, F331): the member picker, the name of a group,
//! what its manager and the others may do, leaving it, its discreet lines.

use disvoice_protocol::{
    ClientMessage, Conversation, ConversationChange, DirectAvailability, DirectEvent,
    DirectRequest, MemberMatch, MemberMatches, Nickname, OnlineUser, Participant, RequestId, Role,
    ServerMessage, Status,
};

use super::super::{BOB, Harness, ME, user};
use super::{SERVER, answer, listed, open, place, section};
use crate::app::command::{Asked, Command};
use crate::app::intent::{DirectIntent, Field, Intent};
use crate::app::view::{MemberPickerView, ModalView};
use crate::state::conversations::fixtures::{group_of, participant, said, update_of};

/// The group of the tests.
pub(super) const GROUP: u64 = 50;
const CARL: u64 = 3;
const DAN: u64 = 4;

/// Me, bob and carl, by arrival.
pub(super) fn trio() -> Vec<Participant> {
    vec![
        participant(ME, "alice"),
        participant(BOB, "bob"),
        participant(CARL, "carl"),
    ]
}

/// Our group, managed by `manager`.
pub(super) fn our_group(manager: u64) -> Conversation {
    group_of(GROUP, trio(), (user(manager), None))
}

/// Our group listed and displayed.
pub(super) fn in_group(manager: u64) -> Harness {
    let mut harness = listed(vec![our_group(manager)]);
    open(&mut harness, GROUP);
    harness
}

pub(super) fn picker(harness: &Harness) -> MemberPickerView {
    match harness.view().modal {
        Some(ModalView::MemberPicker(picker)) => *picker,
        other => panic!("no picker: {other:?}"),
    }
}

pub(super) fn rows(picker: &MemberPickerView) -> Vec<String> {
    picker.rows.iter().map(|row| row.name.clone()).collect()
}

pub(super) fn online(harness: &mut Harness, id: u64, nickname: &str) {
    harness.message(
        SERVER,
        ServerMessage::UserConnected {
            user: OnlineUser {
                user_id: user(id),
                nickname: Nickname::new(nickname).unwrap(),
                role: Role::Member,
                status: Status::Online,
                avatar: None,
            },
        },
    );
}

pub(super) fn pick(harness: &mut Harness, id: u64) {
    harness.intent(Intent::Direct(DirectIntent::Pick(user(id))));
}

/// F318: an unnamed group is named by the others, in the list and in the
/// title, with two avatars; a direct message keeps one.
#[test]
fn a_group_row_has_its_name_and_two_avatars() {
    let harness = in_group(ME);
    let row = &section(&harness).rows[0];
    assert_eq!(row.name, "bob, carl");
    assert!(row.second.is_some(), "two avatars");
    let view = harness.server_view();
    assert_eq!(
        view.chat().map(|chat| chat.title.clone()),
        Some("bob, carl".into())
    );
    assert_eq!(view.members.title, "Participants · 3");
}

/// F321, F331: "+" opens the picker on the online members, the sentence
/// on encryption first; one member ticked opens our direct message.
#[test]
fn the_picker_shows_the_online_members_and_one_opens_a_direct_message() {
    let mut harness = listed(Vec::new());
    let (_, new) = section(&harness).new.expect("+");
    harness.intent(new);
    let shown = picker(&harness);
    assert_eq!(
        shown.notice.as_deref(),
        Some(
            "Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque."
        )
    );
    assert_eq!(rows(&shown), ["bob"], "never me");
    assert_eq!(shown.confirm, None, "nobody ticked");
    pick(&mut harness, BOB);
    let shown = picker(&harness);
    assert!(shown.rows[0].ticked);
    let (label, confirm) = shown.confirm.expect("Écrire");
    assert_eq!(label, "Écrire");
    let commands = harness.intent(confirm);
    assert!(matches!(
        commands.as_slice(),
        [Command::Ask {
            message: ClientMessage::Direct(DirectRequest::OpenDirect { user_id }),
            asked: Asked::OpenDirect,
            ..
        }] if *user_id == user(BOB)
    ));
    assert!(harness.view().modal.is_none());
}

/// F318: several members create a group; nine ticked at most, the tenth
/// is refused with its sentence.
#[test]
fn several_members_create_a_group_of_ten_at_most() {
    let mut harness = listed(Vec::new());
    for id in 10..20 {
        online(&mut harness, id, &format!("m{id}"));
    }
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    for id in 10..19 {
        pick(&mut harness, id);
    }
    assert_eq!(picker(&harness).error, None);
    pick(&mut harness, 19);
    let shown = picker(&harness);
    assert_eq!(
        shown.error.as_deref(),
        Some("Un groupe compte 10 participants au plus.")
    );
    assert_eq!(shown.rows.iter().filter(|row| row.ticked).count(), 9);
    let (label, confirm) = shown.confirm.unwrap();
    assert_eq!(label, "Créer le groupe");
    let commands = harness.intent(confirm);
    let asked: Vec<usize> = commands
        .iter()
        .filter_map(|command| match command {
            Command::Ask {
                message: ClientMessage::Direct(DirectRequest::CreateGroup { user_ids, name }),
                asked: Asked::CreateGroup,
                ..
            } if name.is_none() => Some(user_ids.as_slice().len()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [9]);
}

/// F321: a search asks the server; its 25 members are shown; an empty
/// search brings the online members back.
#[test]
fn a_search_shows_twenty_five_members_then_empty_the_online_ones() {
    let mut harness = listed(Vec::new());
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    let commands = harness.intent(Intent::Edit(Field::MemberQuery, "m".into()));
    let ticket = commands
        .iter()
        .find_map(|command| match command {
            Command::Ask {
                message: ClientMessage::Direct(DirectRequest::SearchMembers { query }),
                asked: Asked::Members(ticket),
                ..
            } if query.as_str() == "m" => Some(*ticket),
            _ => None,
        })
        .expect("search asked");
    assert_eq!(picker(&harness).empty.as_deref(), Some("Recherche…"));
    let members = (100..125)
        .map(|id| MemberMatch {
            user_id: user(id),
            nickname: Nickname::new(format!("m{id}")).unwrap(),
            avatar: None,
            direct: DirectAvailability::Available,
        })
        .collect();
    answer(
        &mut harness,
        Asked::Members(ticket),
        ServerMessage::Direct(DirectEvent::Members {
            request_id: RequestId(2),
            members: MemberMatches::new(members).unwrap(),
        }),
    );
    assert_eq!(picker(&harness).rows.len(), 25);
    let commands = harness.intent(Intent::Edit(Field::MemberQuery, String::new()));
    assert!(commands.is_empty(), "nothing asked");
    assert_eq!(rows(&picker(&harness)), ["bob"]);
}

/// F318: the manager adds, renames and removes; the others only leave,
/// and see no "Remove".
#[test]
fn only_the_manager_adds_renames_and_removes() {
    let mine = in_group(ME).server_view().members;
    let actions = mine.group.expect("group actions");
    assert!(actions.add.is_some() && actions.rename.is_some());
    let removable: Vec<bool> = mine.members.iter().map(|m| m.remove.is_some()).collect();
    assert_eq!(removable, [false, true, true], "never myself");

    let theirs = in_group(BOB).server_view().members;
    let actions = theirs.group.expect("group actions");
    assert_eq!((actions.add, actions.rename), (None, None));
    assert_eq!(actions.leave.0, "Quitter le groupe");
    assert!(theirs.members.iter().all(|member| member.remove.is_none()));

    let mut harness = in_group(BOB);
    harness.intent(Intent::Direct(DirectIntent::AddParticipants(place(GROUP))));
    assert!(harness.view().modal.is_none(), "no picker for another");
}

/// F318: "Remove" and the name are sent to the server, which decides.
#[test]
fn the_manager_removes_and_renames() {
    let mut harness = in_group(ME);
    let commands = harness.intent(Intent::Direct(DirectIntent::Remove(
        place(GROUP),
        user(BOB),
    )));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::Direct(DirectRequest::RemoveParticipant { user_id, .. }),
            ..
        }] if *user_id == user(BOB)
    ));
    harness.intent(Intent::Direct(DirectIntent::Rename(place(GROUP))));
    harness.intent(Intent::Edit(Field::GroupName, "Raid".into()));
    let commands = harness.intent(Intent::Direct(DirectIntent::ConfirmRename));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::Direct(DirectRequest::RenameConversation { name: Some(name), .. }),
            ..
        }] if name.as_str() == "Raid"
    ));
    assert!(harness.view().modal.is_none());
}

/// F319: "Leave this group?"; "Cancel" sends nothing, "Leave" leaves.
#[test]
fn leaving_asks_first_and_cancel_sends_nothing() {
    let mut harness = in_group(BOB);
    let leave = Intent::Direct(DirectIntent::Leave(place(GROUP)));
    assert!(harness.intent(leave.clone()).is_empty());
    let Some(ModalView::LeaveGroup(question)) = harness.view().modal else {
        panic!("question expected");
    };
    assert_eq!(question.question, "Quitter ce groupe ?");
    assert_eq!(question.cancel.0, "Annuler");
    assert!(harness.intent(question.cancel.1).is_empty());
    assert!(harness.view().modal.is_none());
    harness.intent(leave);
    let commands = harness.intent(question.confirm.1);
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::Direct(DirectRequest::LeaveConversation { channel_id }),
            ..
        }] if *channel_id == place(GROUP)
    ));
}

/// F320: the discreet lines of the displayed group stand under the last
/// message; they are not kept once the history is read again.
#[test]
fn discreet_lines_come_live_and_are_not_kept() {
    let mut harness = in_group(ME);
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(90, GROUP, (BOB, "bob"), 3_000),
        },
    );
    let mut four = trio();
    four.push(participant(DAN, "dan"));
    let group = our_group(ME);
    let changes = [
        (four, ConversationChange::Joined { user_id: user(DAN) }),
        (trio(), ConversationChange::Left { user_id: user(DAN) }),
        (
            trio()[..2].to_vec(),
            ConversationChange::Removed {
                user_id: user(CARL),
            },
        ),
    ];
    for (participants, change) in changes {
        let update = update_of(&group, participants, (user(ME), None), change);
        harness.message(
            SERVER,
            ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
        );
    }
    let update = update_of(
        &group,
        trio()[..2].to_vec(),
        (user(ME), Some("Raid")),
        ConversationChange::Renamed,
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
    );
    let lines = |harness: &Harness| {
        let view = harness.server_view();
        let chat = view.chat().unwrap();
        chat.messages.last().map(|message| message.notices.clone())
    };
    assert_eq!(
        lines(&harness).unwrap(),
        [
            "dan a rejoint le groupe.",
            "dan a quitté le groupe.",
            "carl a été retiré du groupe.",
            "Le groupe s'appelle maintenant Raid."
        ]
    );
    harness.intent(Intent::SelectChannel(super::super::channel(
        super::super::ANNONCES,
    )));
    open(&mut harness, GROUP);
    assert_eq!(lines(&harness), Some(Vec::new()));
}

/// F319: removed from the displayed group, its thread closes.
#[test]
fn removed_from_the_displayed_group_its_thread_closes() {
    let mut harness = in_group(BOB);
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(GROUP),
        }),
    );
    let view = harness.server_view();
    assert_ne!(view.chat().map(|chat| chat.id), Some(place(GROUP)));
    assert!(view.direct.as_ref().unwrap().rows.is_empty());
}
