//! The picture of a card's member who is not online (F311): it comes from
//! their profile once read, and after a reconnection only once that
//! profile is read again.

use crate::state::Role;
use disvoice_protocol::{ProfileEvent, RequestId, ServerMessage};

use super::member_card::{card, fetched, open_card, profile};
use super::photos::{SERVER, arrive, avatar, fetches, key, picture};
use super::{Harness, user};
use crate::app::command::{Asked, Command};
use crate::servers::{ConnectionStatus, ServerEventKind};

/// Carol, member 7, is not online and wrote nothing near.
const CAROL: u64 = 7;

/// The answer to the `fetch_profile` of ticket `ticket`: carol's profile
/// under the picture "pc".
fn answer(harness: &mut Harness, ticket: u64) -> Vec<Command> {
    let mut read = profile(CAROL, "carol");
    read.status = None;
    read.avatar = Some(avatar("pc"));
    let answer = ServerMessage::Profile(ProfileEvent::Profile {
        request_id: RequestId(1),
        profile: read,
    });
    let reply = (Asked::Profile(ticket), Ok(answer));
    harness.model.reply_arrived(SERVER, reply, &harness.states)
}

/// Carol's card open, her profile read and her picture arrived.
fn carol_shown() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let opened = harness.intent(open_card(CAROL));
    let ticket = fetched(&opened, CAROL).expect("fetch_profile");
    assert!(fetches(&opened).is_empty(), "nothing known yet");
    assert_eq!(fetches(&answer(&mut harness, ticket)), ["pc"]);
    arrive(&mut harness, "pc", picture(8, 8));
    assert_eq!(card(&harness).photo, Some(key("pc")));
    harness
}

/// F311: the profile read is all that names her picture: it is asked for
/// as soon as the profile arrives.
#[test]
fn an_offline_member_s_picture_comes_with_the_profile() {
    let harness = carol_shown();
    assert!(harness.model.card().is_some());
    assert_eq!(
        harness
            .server_view()
            .members
            .members
            .iter()
            .find(|m| m.user == user(CAROL)),
        None
    );
}

/// After a reconnection the online list does not confirm carol: her card
/// shows her initials until her profile is read again.
#[test]
fn after_a_reconnection_the_profile_is_read_again_first() {
    let mut harness = carol_shown();
    let welcome = harness.event(SERVER, ServerEventKind::Synchronized);
    let ticket = fetched(&welcome, CAROL).expect("profile read again");
    let connected = ServerEventKind::Status(ConnectionStatus::Connected);
    assert!(fetches(&harness.event(SERVER, connected)).is_empty());
    assert_eq!(card(&harness).photo, None);
    assert!(fetches(&answer(&mut harness, ticket)).is_empty(), "kept");
    assert_eq!(card(&harness).photo, Some(key("pc")));
}
