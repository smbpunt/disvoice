//! A member's card across servers (F308, F310): opened on the home for
//! the server of the entry, its actions go to that server, "Edit my
//! profile" opens my profile there; a card of another server replaces
//! the open one.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ProfileRequest, UserId};

use super::member_card_places::click;
use super::{BOB, Harness, ME, user};
use crate::app::command::{Asked, Command};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{CardAnchor, CardTarget, Field, GestureIntent, Intent, MemberCardIntent};
use crate::servers::ServerId;

const ONE: ServerId = ServerId(1);
const TWO: ServerId = ServerId(2);

/// "Un" and "Deux", where I have `role` on both, the home on screen.
fn at_home(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.connect(2, "Deux", role);
    harness.intent(Intent::OpenHome);
    harness
}

fn act(harness: &mut Harness, action: MemberCardIntent) -> Vec<Command> {
    harness.intent(Intent::MemberCard(action))
}

/// Server of the card open, if any.
fn card_server(harness: &Harness) -> Option<ServerId> {
    harness.model.card().map(|card| card.server)
}

/// The server and the member of the `fetch_profile` of my profile page.
fn my_profile_read(commands: &[Command]) -> Option<(ServerId, UserId)> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            server,
            message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id }),
            asked: Asked::MyProfile(_),
        } => Some((*server, *user_id)),
        _ => None,
    })
}

/// F310: "Edit my profile" on my card opened on the home for "Deux"
/// opens the "Profile" tab of "Deux", not of the first server.
#[test]
fn edit_mine_from_the_home_opens_the_profile_of_the_card_server() {
    let mut harness = at_home(Role::Member);
    let mine = CardTarget::new(TWO, user(ME));
    assert_eq!(click(&mut harness, mine), Some((TWO, user(ME))));
    let commands = act(&mut harness, MemberCardIntent::EditMine);
    assert_eq!(my_profile_read(&commands), Some((TWO, user(ME))));
    assert_eq!(card_server(&harness), None);
}

/// F308, F310: an admin action of a card opened on the home leaves for
/// the server of the entry.
#[test]
fn an_admin_action_from_the_home_goes_to_the_entry_server() {
    let mut harness = at_home(Role::Admin);
    click(&mut harness, CardTarget::new(TWO, user(BOB)));
    let commands = act(&mut harness, MemberCardIntent::Kick);
    let sent = commands.iter().find_map(|command| match command {
        Command::Request {
            server,
            message: ClientMessage::Kick { user_id, .. },
            ..
        } => Some((*server, *user_id)),
        _ => None,
    });
    assert_eq!(sent, Some((TWO, user(BOB))));
}

/// F306, F308: a card of "Deux" replaces the open card of "Un".
#[test]
fn a_card_of_another_server_replaces_the_open_one() {
    let mut harness = at_home(Role::Member);
    click(&mut harness, CardTarget::new(ONE, user(BOB)));
    assert_eq!(card_server(&harness), Some(ONE));
    let second = click(&mut harness, CardTarget::new(TWO, user(BOB)));
    assert_eq!(second, Some((TWO, user(BOB))));
    assert_eq!(card_server(&harness), Some(TWO));
}

/// F306, F587: a nickname being typed is saved on its server when a card of
/// another one takes the place.
#[test]
fn another_card_saves_the_nickname_being_typed_on_its_server() {
    let mut harness = at_home(Role::Admin);
    click(&mut harness, CardTarget::new(ONE, user(BOB)));
    let target = EditTarget::Nickname(ONE, user(BOB));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    harness.intent(Intent::Edit(Field::Rename, "Robert".to_owned()));
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    let other = MemberCardIntent::Open(CardTarget::new(TWO, user(BOB)), anchor);
    let commands = act(&mut harness, other);
    let renamed = commands.iter().find_map(|command| match command {
        Command::Request {
            server,
            message: ClientMessage::Profile(ProfileRequest::SetNickname { user_id, .. }),
            ..
        } => Some((*server, *user_id)),
        _ => None,
    });
    assert_eq!(renamed, Some((ONE, user(BOB))));
    assert_eq!(card_server(&harness), Some(TWO));
}
