//! « Voir comme » (F610): its eyes, what it asks the server and shows, when it
//! reads again and when it closes. Its words: `words`.

mod words;

use std::sync::Arc;

use disvoice_protocol::{
    AccessAnswer, AccessGrant, AccessLack, AccessSubject, CategoryId, ChannelAction, ClientMessage,
    ErrorCode, ExplainedAction, ExplainedActions, Nickname, ProfileEvent, RoleId, RoleIds,
    ServerMessage, ServerRight, SettingsEvent, SettingsRequest, SettingsScope,
};

use super::admin_channels::{layout, rows};
use super::admin_member_lists::{due, members_tab, row};
use super::admin_page_escape::page;
use super::admin_roles::{HELPER, MEMBER, MODERATOR, chain, told};
use super::storage::{A, TestClock, panel};
use super::{ANNONCES, BOB, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminSeeAsIntent, AdminTab, AdminTarget, Field, GestureIntent, Intent,
};
use crate::app::member_lists::fake::{Server, gone};
use crate::app::view::{SeeAsView, SelectView};
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};
use crate::state::Role;
use crate::state::role::fixtures::{FRIEND, giving};

const EVERYONE: u64 = 3;

fn role_id(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

fn role(id: u64) -> AccessSubject {
    AccessSubject::Role {
        role_id: role_id(id),
    }
}

fn member(id: u64) -> AccessSubject {
    AccessSubject::Member { user_id: user(id) }
}

/// This tab, the clock stopped.
fn tab(tab: AdminTab) -> Harness {
    let mut harness = page(tab);
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.message(A, told(&chain()));
    harness
}

fn act(harness: &mut Harness, action: AdminSeeAsIntent) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::SeeAs(action)))
}

fn shown(harness: &Harness) -> Option<SeeAsView> {
    panel(harness).see_as
}

/// What the page asks for among the effects, if it does.
fn asked(commands: &[Command]) -> Option<(u64, ChannelAndSubject)> {
    let mut asked = commands.iter().filter_map(|command| match command {
        Command::Request {
            server: A,
            message:
                ClientMessage::Settings(SettingsRequest::ExplainAccess {
                    channel_id,
                    subject,
                }),
            purpose: Purpose::SeeAs(ticket),
        } => Some((*ticket, (channel_id.get(), *subject))),
        _ => None,
    });
    let first = asked.next();
    assert_eq!(asked.count(), 0, "one request at a time");
    first
}

type ChannelAndSubject = (u64, AccessSubject);

fn explained(answers: Vec<(ChannelAction, AccessAnswer)>) -> ExplainedActions {
    let actions = answers.into_iter();
    let actions = actions.map(|(action, answer)| ExplainedAction { action, answer });
    ExplainedActions::new(actions.collect()).unwrap()
}

/// The server explains this choice.
fn answer(
    harness: &mut Harness,
    (at, subject): ChannelAndSubject,
    actions: ExplainedActions,
) -> Vec<Command> {
    let event = SettingsEvent::AccessExplained {
        channel_id: channel(at),
        subject,
        actions,
    };
    harness.message(A, ServerMessage::Settings(event))
}

fn refuse(harness: &mut Harness, ticket: u64, error: RequestError) -> Vec<Command> {
    let states = &harness.states;
    harness
        .model
        .request_answered(A, Purpose::SeeAs(ticket), Err(error), states)
}

/// An admin who may write: enough to tell an answer from another.
fn yes() -> ExplainedActions {
    explained(vec![(
        ChannelAction::Write,
        AccessAnswer::Yes(AccessGrant::Admin),
    )])
}

fn no() -> ExplainedActions {
    explained(vec![(
        ChannelAction::Write,
        AccessAnswer::No(AccessLack::SwitchedOff),
    )])
}

/// « Oui » or « Non » to each action shown.
fn answers(harness: &Harness) -> Vec<String> {
    let actions = shown(harness).expect("the page").actions;
    actions.into_iter().map(|action| action.answer).collect()
}

/// The page of « Aide », answered.
fn read() -> Harness {
    let mut harness = tab(AdminTab::Roles);
    let sent = act(&mut harness, AdminSeeAsIntent::Subject(role(HELPER)));
    let (_, chosen) = asked(&sent).expect("asked at once");
    answer(&mut harness, chosen, yes());
    harness
}

fn labels(select: &SelectView) -> Vec<&str> {
    let options = select.options.iter();
    options.map(|option| option.label.as_str()).collect()
}

/// F610: the eye of a role or of a member shows them in the first channel of
/// the list, that of a channel shows everybody there; each asks at once.
#[test]
fn every_row_has_an_eye() {
    let roles = tab(AdminTab::Roles);
    let listed = panel(&roles).roles;
    let all = listed.top.iter().chain(&listed.created);
    let eyes = all
        .chain(&listed.bottom)
        .map(|role| (role.id, &role.see_as));
    let mut cases = Vec::new();
    for (role_id, eye) in eyes {
        let subject = AccessSubject::Role { role_id };
        cases.push((AdminTab::Roles, eye.clone(), (ANNONCES, subject)));
    }
    assert_eq!(cases.len(), 6);
    let channels = panel(&tab(AdminTab::Channels));
    for channel in rows(&channels) {
        let expected = (channel.id.get(), role(EVERYONE));
        cases.push((AdminTab::Channels, channel.see_as.clone(), expected));
    }
    assert_eq!(cases.len(), 9);
    for (at, eye, expected) in cases {
        let mut harness = tab(at);
        let eye = eye.expect("an eye");
        assert_eq!(eye.label, "Voir comme");
        let sent = harness.intent(eye.intent);
        assert_eq!(asked(&sent).expect("asked").1, expected);
        let view = shown(&harness).expect("the page");
        assert_eq!(view.note.as_deref(), Some("Lecture des droits…"));
    }
}

/// F610: a member has one too, connected or not, me included; the name of who
/// is away stays on the page, and follows.
#[test]
fn a_member_offline_is_seen_too() {
    let server = Server {
        offline: vec![gone(5, 10)],
        bans: Vec::new(),
    };
    for (id, name) in [(ME, "alice"), (BOB, "bob"), (5, "m5")] {
        let mut harness = members_tab(&server);
        let eye = row(&harness, id).see_as.expect("an eye");
        let sent = harness.intent(eye.intent);
        assert_eq!(asked(&sent).expect("asked").1, (ANNONCES, member(id)));
        let subject = shown(&harness).expect("the page").subject;
        assert_eq!(subject.value, name);
        let offered = labels(&subject).into_iter().filter(|label| *label == name);
        assert_eq!(offered.count(), 1);
        let renamed = ProfileEvent::NicknameChanged {
            user_id: user(id),
            nickname: Nickname::new("zoé").unwrap(),
        };
        harness.message(A, ServerMessage::Profile(renamed));
        let subject = shown(&harness).expect("the page").subject;
        assert_eq!(subject.value, "zoé");
        // Still offered once a role is shown.
        act(&mut harness, AdminSeeAsIntent::Subject(role(EVERYONE)));
        let subject = shown(&harness).expect("the page").subject;
        assert!(labels(&subject).contains(&"zoé"));
    }
}

/// F610, F601: for the admins only; a server without a channel has nothing to
/// show.
#[test]
fn the_eyes_are_for_the_admins() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let rights = [ServerRight::ManageChannels, ServerRight::ManageMembers];
    let told = crate::state::role::fixtures::told(giving(&rights, &[FRIEND]));
    harness.message(A, told);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let view = panel(&harness);
    assert!(!rows(&view).is_empty());
    assert!(rows(&view).iter().all(|row| row.see_as.is_none()));
    assert!(view.members.members().all(|row| row.see_as.is_none()));
    let sent = act(&mut harness, AdminSeeAsIntent::Channel(channel(SALON)));
    assert_eq!((asked(&sent), shown(&harness)), (None, None));

    let mut harness = tab(AdminTab::Roles);
    layout(&mut harness, |_, channels| channels.clear());
    assert!(panel(&harness).roles.top[0].see_as.is_none());
    act(&mut harness, AdminSeeAsIntent::Subject(role(HELPER)));
    assert_eq!(shown(&harness), None);
}

/// F610: the channels in the order of the list; the roles, then the members. A
/// choice keeps the other one, drops the answer shown and asks at once; the
/// answer to the former choice is ignored.
#[test]
fn the_two_choices() {
    let mut harness = read();
    let view = shown(&harness).expect("the page");
    assert_eq!(labels(&view.channel), ["annonces", "discussion", "salon"]);
    assert_eq!(view.subject.value, "Rôle : Aide");
    let expected = [
        "Rôle : Admin",
        "Rôle : Aide",
        "Rôle : Modérateur",
        "Rôle : Membre",
        "Rôle : Visiteur",
        "Rôle : Tout le monde",
        "alice",
        "bob",
    ];
    assert_eq!(labels(&view.subject), expected);
    assert_eq!(answers(&harness), ["Oui"]);

    let salon = view.channel.options[2].intent.clone().expect("a choice");
    let (ticket, old) = asked(&harness.intent(salon)).expect("asked at once");
    assert_eq!(old, (SALON, role(HELPER)));
    assert!(answers(&harness).is_empty());
    let bob = shown(&harness).expect("the page").subject.options[7]
        .intent
        .clone();
    let (_, chosen) = asked(&harness.intent(bob.expect("a choice"))).expect("asked");
    assert_eq!(chosen, (SALON, member(BOB)));
    answer(&mut harness, old, yes());
    refuse(&mut harness, ticket, RequestError::Interrupted);
    let view = shown(&harness).expect("the page");
    assert_eq!(view.note.as_deref(), Some("Lecture des droits…"));
    answer(&mut harness, chosen, no());
    assert_eq!(answers(&harness), ["Non"]);
    assert_eq!(harness.model.members_due_in(), None);
}

/// F610: what may change the answer makes it read again, after a pause and
/// once for all; the one at hand stays meanwhile. Anything else does not.
#[test]
fn the_page_follows_the_server() {
    let features = disvoice_protocol::ServerFeatures::default();
    for event in [
        ServerMessage::Settings(SettingsEvent::SettingsChanged),
        told(&chain()),
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: disvoice_protocol::VoiceLeaveReason::Left,
        },
        ServerMessage::Direct(disvoice_protocol::DirectEvent::ServerFeaturesChanged { features }),
    ] {
        let mut harness = read();
        for _ in 0..3 {
            let sent = harness.message(A, event.clone());
            assert_eq!(asked(&sent), None, "{event:?}");
        }
        let (_, chosen) = asked(&due(&mut harness)).expect("again");
        assert_eq!(chosen, (ANNONCES, role(HELPER)));
        assert_eq!(answers(&harness), ["Oui"]);
        answer(&mut harness, chosen, no());
        assert_eq!(answers(&harness), ["Non"]);
        assert_eq!(harness.model.members_due_in(), None);
    }
    let mut harness = read();
    layout(&mut harness, |_, channels| channels.reverse());
    assert!(asked(&due(&mut harness)).is_some(), "a channel moved");

    let mut harness = read();
    harness.message(A, ServerMessage::UserDisconnected { user_id: user(BOB) });
    assert_eq!(harness.model.members_due_in(), None);
}

/// F610: a refusal is said, asked again after a while, and forgotten by the
/// next answer.
#[test]
fn a_refusal_is_said() {
    let mut harness = tab(AdminTab::Roles);
    let sent = act(&mut harness, AdminSeeAsIntent::Subject(role(HELPER)));
    let (ticket, _) = asked(&sent).expect("asked");
    let refused = RequestError::Rejected(ErrorCode::Internal);
    refuse(&mut harness, ticket, refused);
    let note = shown(&harness).expect("the page").note.expect("why");
    assert!(
        note.starts_with("Les droits n'ont pas pu être lus : "),
        "{note}"
    );
    let wait = harness.model.members_due_in();
    assert_eq!(wait, Some(std::time::Duration::from_secs(10)), "no hurry");
    let (_, chosen) = asked(&due(&mut harness)).expect("again");
    answer(&mut harness, chosen, yes());
    assert_eq!(shown(&harness).expect("the page").note, None);
}

/// F579: a cut link keeps the page, whose way back answers; nothing leaves
/// before the link is back, then it is read again.
#[test]
fn a_cut_keeps_the_page() {
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    let cut = || {
        let mut harness = read();
        harness.event(A, ServerEventKind::Status(lost.clone()));
        harness
    };
    let mut harness = cut();
    let sent = act(&mut harness, AdminSeeAsIntent::Channel(channel(SALON)));
    assert_eq!(asked(&sent), None);
    assert_eq!(answers(&harness), ["Oui"]);
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
    let back = harness.event(A, ServerEventKind::Synchronized);
    assert_eq!(asked(&back).expect("again").1, (ANNONCES, role(HELPER)));

    let mut harness = cut();
    act(&mut harness, AdminSeeAsIntent::Close);
    assert_eq!(shown(&harness), None);
}

/// F578, F610: Escape closes an open choice, then goes back to the list, then
/// closes the page; the way back and another tab do too. What was open in the
/// tab is found again.
#[test]
fn escape_goes_back_to_the_list() {
    let mut harness = tab(AdminTab::Roles);
    let settings = crate::app::intent::AdminRoleIntent::OpenSettings(role_id(MEMBER));
    harness.intent(Intent::Admin(AdminIntent::Roles(settings)));
    act(&mut harness, AdminSeeAsIntent::Subject(role(MODERATOR)));
    let choice = shown(&harness).expect("the page").channel;
    harness.intent(choice.opening().expect("a choice"));
    assert!(shown(&harness).expect("the page").channel.open.is_some());
    harness.intent(Intent::Cancel);
    assert!(shown(&harness).expect("the page").channel.open.is_none());
    harness.intent(Intent::Cancel);
    let view = panel(&harness);
    assert!(view.see_as.is_none() && view.roles.settings.is_some());
    harness.intent(Intent::Cancel);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());

    let mut harness = read();
    let back = shown(&harness).expect("the page").back;
    assert_eq!(back.label, "Retour à la liste");
    harness.intent(back.intent);
    assert_eq!(shown(&harness), None);

    let mut harness = read();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
    assert_eq!(shown(&harness), None);
}

/// F610: back to the list once the channel or the role shown is gone, with the
/// choice that was open; a tab lost takes the page along.
#[test]
fn what_is_gone_closes_the_page() {
    let opened = || {
        let mut harness = read();
        let choice = shown(&harness).expect("the page").subject;
        harness.intent(choice.opening().expect("a choice"));
        harness
    };
    let mut harness = opened();
    layout(&mut harness, |_, channels| {
        channels.retain(|channel| channel.id.get() != ANNONCES);
    });
    assert_eq!(shown(&harness), None);
    assert!(harness.view().open_select.is_none());

    let mut harness = opened();
    harness.message(A, told(&chain()[1..]));
    assert_eq!(shown(&harness), None);
    assert!(harness.view().open_select.is_none());

    let mut harness = tab(AdminTab::Channels);
    act(&mut harness, AdminSeeAsIntent::Channel(channel(SALON)));
    let rights = [ServerRight::ManageChannels];
    let told = crate::state::role::fixtures::told(giving(&rights, &[FRIEND]));
    harness.message(A, told);
    assert_eq!(panel(&harness).tab, AdminTab::Channels);
    assert_eq!(shown(&harness), None, "no longer for me");
}

/// F568: the list is no longer there: a name being changed on it is saved, as
/// by another tab, and Enter creates nothing.
#[test]
fn the_fields_of_the_list_are_left() {
    let mut harness = tab(AdminTab::Channels);
    let target = EditTarget::Place(A, AdminTarget::Channel(channel(SALON)));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    harness.intent(Intent::Edit(Field::Rename, "raid".into()));
    let sent = act(&mut harness, AdminSeeAsIntent::Channel(channel(SALON)));
    let renames = sent.iter().filter(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::RenameChannel { .. },
                ..
            }
        )
    });
    assert_eq!(renames.count(), 1, "{sent:?}");
    assert!(harness.view().renaming.is_none());
}
