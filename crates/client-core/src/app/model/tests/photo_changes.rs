//! What a picture shown must match (F300, F301, F303, F311): the
//! identifier the state gives at that place, online or not, after a
//! reconnection; a passing failure tried again later, at most twice; the
//! "Profile" tab with the pictures hidden.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::Role;

use super::photos::{
    CAROL, SERVER, arrive, avatar, back, fetches, key, picture, pictured, set_avatar,
};
use super::profile_page::{mine, shown};
use super::profile_photo::{chosen, prepared};
use super::storage::{TestClock, advance};
use super::{BOB, Harness, ME, user, welcome};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, ProfileIntent};
use crate::app::model::transfers::TransferEvent;
use crate::i18n::TransferWhy;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};
use crate::state::ServerState;

/// Carol's picture in the thread.
fn carol_photo(harness: &Harness) -> Option<crate::app::PhotoKey> {
    let chat = harness.server_view().chat().cloned().unwrap();
    chat.messages[0].author_photo.clone()
}

fn bob_photo(harness: &Harness) -> Option<crate::app::PhotoKey> {
    let members = harness.server_view().members.members;
    members.into_iter().find(|m| m.user == user(BOB))?.photo
}

fn offered(harness: &Harness) -> Vec<crate::app::PhotoKey> {
    harness.view().photos.into_iter().map(|(k, _)| k).collect()
}

fn failed(harness: &mut Harness, id: &str, why: TransferWhy) -> Vec<Command> {
    let event = TransferEvent::PhotoFetchFailed {
        server: SERVER,
        avatar: avatar(id),
        why,
    };
    harness.model.transfer_event(event, &harness.states)
}

/// F303, F311: carol is not online; her picture removed by an admin
/// leaves the thread and memory at once; a new one shows once arrived.
#[test]
fn the_picture_of_a_member_offline_follows_its_changes() {
    let (mut harness, _) = pictured();
    assert_eq!(carol_photo(&harness), Some(key("pc")));
    assert!(fetches(&set_avatar(&mut harness, CAROL, None)).is_empty());
    assert_eq!(carol_photo(&harness), None);
    assert!(!offered(&harness).contains(&key("pc")));
    assert_eq!(
        fetches(&set_avatar(&mut harness, CAROL, Some("pc2"))),
        ["pc2"]
    );
    assert_eq!(carol_photo(&harness), None, "initials until it arrived");
    arrive(&mut harness, "pc2", picture(8, 8));
    assert_eq!(carol_photo(&harness), Some(key("pc2")));
}

/// F300: while the server reconnects its pictures stay (no flicker); the
/// `welcome` checks them: bob changed his meanwhile, the former leaves and
/// the new one is asked for.
#[test]
fn a_reconnection_checks_the_pictures_kept() {
    let (mut harness, _) = pictured();
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    assert!(fetches(&harness.event(SERVER, ServerEventKind::Status(cut))).is_empty());
    assert_eq!(bob_photo(&harness), Some(key("pb")));
    let mut renewed = welcome("Un", Role::Member);
    for online in &mut renewed.server.users {
        if online.user_id == user(BOB) {
            online.avatar = Some(avatar("pb2"));
        }
        if online.user_id == user(ME) {
            online.avatar = Some(avatar("pa"));
        }
    }
    harness
        .states
        .servers
        .insert(SERVER, ServerState::from_welcome(&renewed));
    assert_eq!(back(&mut harness), ["pb2"]);
    assert_eq!(bob_photo(&harness), None);
    assert!(!offered(&harness).contains(&key("pb")));
    assert_eq!(harness.server_view().me_photo, Some(key("pa")));
}

/// A server whose clock is stopped, bob's picture asked for.
fn asked_for_bob() -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Un", Role::Member);
    assert_eq!(fetches(&set_avatar(&mut harness, BOB, Some("pb"))), ["pb"]);
    harness
}

/// F300: a `503` is tried again, 30 s later at the earliest, at most
/// twice, never from the failure itself; then initials until the next
/// session.
#[test]
fn a_busy_server_is_tried_again_twice() {
    let mut harness = asked_for_bob();
    for _ in 0..2 {
        assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Status(503))).is_empty());
        assert!(harness.model.photo_retry_waiting());
        assert!(fetches(&set_avatar(&mut harness, ME, None)).is_empty());
        advance(&mut harness, Duration::from_secs(29));
        assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
        advance(&mut harness, Duration::from_secs(1));
        let again = harness.model.settle_photos(&harness.states);
        assert_eq!(fetches(&again), ["pb"]);
    }
    assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Status(503))).is_empty());
    assert!(!harness.model.photo_retry_waiting());
    advance(&mut harness, Duration::from_secs(600));
    assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
    assert_eq!(bob_photo(&harness), None);
    assert_eq!(back(&mut harness), ["pb"], "the next session asks again");
}

/// F300: a `503`, then the picture arrives: nothing waits any more, and
/// a later `503` of a new picture is tried again in its turn.
#[test]
fn an_arrival_ends_the_wait() {
    let mut harness = asked_for_bob();
    assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Status(503))).is_empty());
    advance(&mut harness, Duration::from_secs(30));
    assert_eq!(
        fetches(&harness.model.settle_photos(&harness.states)),
        ["pb"]
    );
    arrive(&mut harness, "pb", picture(8, 8));
    assert!(!harness.model.photo_retry_waiting());
    assert_eq!(
        fetches(&set_avatar(&mut harness, BOB, Some("pb2"))),
        ["pb2"]
    );
    assert!(fetches(&failed(&mut harness, "pb2", TransferWhy::Status(503))).is_empty());
    assert!(harness.model.photo_retry_waiting());
}

/// F300: a network failure is tried again later, not from the failure
/// event, even long after; a `404` waits for the next session.
#[test]
fn a_network_failure_is_tried_again_a_404_is_not() {
    let mut harness = asked_for_bob();
    advance(&mut harness, Duration::from_secs(60));
    assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Network)).is_empty());
    advance(&mut harness, Duration::from_secs(30));
    let again = harness.model.settle_photos(&harness.states);
    assert_eq!(fetches(&again), ["pb"]);
    assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Status(404))).is_empty());
    advance(&mut harness, Duration::from_secs(600));
    assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
    assert!(!harness.model.photo_retry_waiting());
}

/// F301: pictures hidden, the "Profile" tab shows my initials and no
/// preview, says why; choosing, saving and removing stay possible.
#[test]
fn the_profile_tab_with_the_pictures_hidden() {
    let mut harness = Harness::new();
    harness.intent(Intent::Files(FilesIntent::ToggleProfilePhotos));
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let part = mine(&harness).photo.unwrap();
    assert_eq!(
        part.hidden.as_deref(),
        Some("Les photos de profil sont masquées sur cet appareil.")
    );
    assert_eq!(shown(&harness).photo, None);
    assert!(part.has_photo);
    let saved = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    assert!(!saved.is_empty(), "saving stays possible");
    let mut harness = Harness::new();
    harness.intent(Intent::Files(FilesIntent::ToggleProfilePhotos));
    chosen(&mut harness);
    harness.intent(Intent::Profile(ProfileIntent::RemovePhoto));
    let removed = harness.intent(Intent::Profile(ProfileIntent::ConfirmRemovePhoto));
    assert!(!removed.is_empty(), "removing stays possible");
}

/// F300: the file session refused (`401`) while the server stays
/// connected: the fetches stop and nothing is asked before the next
/// `welcome`.
#[test]
fn without_file_access_nothing_is_asked() {
    let mut harness = asked_for_bob();
    assert_eq!(fetches(&set_avatar(&mut harness, ME, Some("pa"))), ["pa"]);
    // The token refused: the manager closes the file session.
    harness.states.open.remove(&SERVER);
    let lost = failed(&mut harness, "pb", TransferWhy::Lost);
    assert_eq!(super::photos::cancels(&lost), ["pa"]);
    assert!(fetches(&set_avatar(&mut harness, BOB, Some("pb2"))).is_empty());
    advance(&mut harness, Duration::from_secs(600));
    assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
    assert_eq!(back(&mut harness), ["pa", "pb2"]);
}

/// F300: a server removed from the list takes its pictures with it.
#[test]
fn a_server_removed_takes_its_pictures() {
    let (mut harness, _) = pictured();
    assert_eq!(offered(&harness).len(), 3);
    harness.intent(Intent::RemoveServer(SERVER));
    harness.intent(Intent::ConfirmRemoveServer);
    assert!(offered(&harness).is_empty());
    assert_eq!(harness.model.files.photos.len(), 0);
}
