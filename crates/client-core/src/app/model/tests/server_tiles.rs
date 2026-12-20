//! The tile of a server in every place (F363, F364), without a network:
//! the picture the server says is fetched once, then named by the home,
//! "Your servers" and the channel panel; initials while it is not in
//! memory, while the pictures are hidden (nothing fetched then), or once
//! the server removes it. The last one is kept for a server not
//! connected, erased at connection when the server has none any more,
//! forgotten with the server.

use std::collections::HashMap;

use disvoice_protocol::Role;

use super::Harness;
use super::home::home;
use super::library::library;
use super::photos::{cancels, fetches, picture};
use super::server_photo::{UN, avatar, photo_changed, photo_feature};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent};
use crate::app::model::photos::PhotoKey;
use crate::app::model::transfers::TransferEvent;
use crate::app::server_photos::{DiskChange, Kept, ServerPhotos};
use crate::app::view::HomePage;
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

fn key(id: &str) -> PhotoKey {
    PhotoKey::server(UN, &avatar(id))
}

/// The picture of every tile of "Un": the home, "Your servers", then
/// the channel panel once it is displayed.
fn tiles(harness: &mut Harness) -> Vec<Option<PhotoKey>> {
    harness.intent(Intent::OpenHome);
    let mut shown: Vec<Option<PhotoKey>> = match home(harness).page {
        HomePage::Calm(calm) => {
            let live = calm.live.into_iter().filter(|room| room.server == UN);
            let chips = calm.others.into_iter().filter(|chip| chip.server == UN);
            live.map(|room| room.photo)
                .chain(chips.map(|chip| chip.photo))
                .collect()
        }
        HomePage::Busy(busy) => busy.cards.into_iter().map(|card| card.photo).collect(),
    };
    harness.intent(Intent::OpenServers);
    let view = library(harness);
    shown.extend(view.unfiled.iter().map(|card| card.photo.clone()));
    harness.intent(Intent::SelectServer(UN));
    if harness.model.slot(UN).is_some_and(|slot| slot.is_online()) {
        shown.push(harness.server_view().photo);
    }
    assert!(!shown.is_empty());
    shown
}

fn arrive(harness: &mut Harness, id: &str) -> Vec<Command> {
    let event = TransferEvent::PhotoFetched {
        server: UN,
        avatar: avatar(id),
        bytes: picture(8, 8),
    };
    harness.model.transfer_event(event, &harness.states)
}

fn disk(commands: &[Command]) -> Vec<&DiskChange> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::ServerPhotoDisk(change) => Some(change),
            _ => None,
        })
        .collect()
}

/// F363: the picture said is fetched once, kept on the disk, then every
/// tile names it, and the screen is offered its bytes once.
#[test]
fn every_tile_shows_the_picture_of_the_server() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert!(tiles(&mut harness).iter().all(Option::is_none));
    assert_eq!(fetches(&photo_changed(&mut harness, Some("s1"))), ["s1"]);
    // Not in memory yet: initials.
    assert!(tiles(&mut harness).iter().all(Option::is_none));
    let written = arrive(&mut harness, "s1");
    assert!(matches!(disk(&written).as_slice(), [DiskChange::Save(..)]));
    let shown = tiles(&mut harness);
    assert!(shown.len() >= 3, "{shown:?}");
    assert!(shown.iter().all(|photo| *photo == Some(key("s1"))));
    let offered = harness.view().photos;
    assert_eq!(offered.iter().filter(|(k, _)| *k == key("s1")).count(), 1);
}

/// F363: changed live, the new picture replaces the old one; removed, the
/// tiles go back to the initials and the file is erased.
#[test]
fn a_live_change_replaces_or_removes_the_picture() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    photo_changed(&mut harness, Some("s1"));
    arrive(&mut harness, "s1");
    let changed = photo_changed(&mut harness, Some("s2"));
    assert_eq!(fetches(&changed), ["s2"]);
    assert!(tiles(&mut harness).iter().all(Option::is_none));
    arrive(&mut harness, "s2");
    assert!(
        tiles(&mut harness)
            .iter()
            .all(|photo| *photo == Some(key("s2")))
    );

    let removed = photo_changed(&mut harness, None);
    assert!(matches!(disk(&removed).as_slice(), [DiskChange::Forget(_)]));
    assert!(tiles(&mut harness).iter().all(Option::is_none));
}

/// F364: "Hide pictures" ticked, the tiles show the initials, nothing is
/// fetched and a fetch on its way stops; unticked, it is fetched.
#[test]
fn hidden_pictures_show_initials_and_fetch_nothing() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    photo_changed(&mut harness, Some("s1"));
    let hidden = harness.intent(Intent::Files(FilesIntent::ToggleProfilePhotos));
    assert_eq!(cancels(&hidden), ["s1"]);
    assert!(fetches(&photo_changed(&mut harness, Some("s2"))).is_empty());
    assert!(tiles(&mut harness).iter().all(Option::is_none));
    assert!(harness.view().photos.is_empty());
    let shown = harness.intent(Intent::Files(FilesIntent::ToggleProfilePhotos));
    assert_eq!(fetches(&shown), ["s2"]);
}

/// The picture kept for "serveur1.example.org" at launch.
fn launched_with(harness: &mut Harness, id: &str) {
    let address = "serveur1.example.org".parse().unwrap();
    let kept = Kept {
        avatar: avatar(id),
        bytes: picture(8, 8),
    };
    harness.model.server_photos = ServerPhotos::loaded(HashMap::from([(address, kept)]));
}

/// The server "Un" in the list, not connected yet.
fn listed(harness: &mut Harness) {
    let saved = super::saved("serveur1.example.org");
    harness.model.saved.add(saved.clone());
    harness
        .model
        .server_added(saved, crate::app::command::Origin::Saved, Ok(UN));
}

/// F363: a server not connected shows the picture kept on the disk; the
/// same picture said at connection is neither fetched nor erased.
#[test]
fn a_server_not_connected_shows_the_kept_picture() {
    let mut harness = Harness::new();
    launched_with(&mut harness, "s1");
    listed(&mut harness);
    harness.intent(Intent::OpenServers);
    assert_eq!(library(&harness).unfiled[0].photo, Some(key("s1")));

    let mut welcome = super::welcome("Un", Role::Member);
    welcome.server.photo = Some(avatar("s1"));
    let state = crate::state::ServerState::from_welcome(&welcome);
    harness.states.servers.insert(UN, state);
    let mut commands = harness.event(UN, ServerEventKind::Synchronized);
    commands.extend(harness.event(UN, ServerEventKind::Status(ConnectionStatus::Connected)));
    assert!(
        fetches(&commands).is_empty() && disk(&commands).is_empty(),
        "{commands:?}"
    );
    assert!(
        tiles(&mut harness)
            .iter()
            .all(|photo| *photo == Some(key("s1")))
    );

    // Cut, its tile keeps the picture.
    let stopped = ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked));
    harness.event(UN, stopped);
    harness.intent(Intent::OpenServers);
    assert_eq!(library(&harness).unfiled[0].photo, Some(key("s1")));
}

/// F363: at connection, a server that no longer has a picture erases the
/// kept one; removed from the list, its picture is forgotten.
#[test]
fn the_kept_picture_is_erased_at_connection_or_with_the_server() {
    let mut harness = Harness::new();
    launched_with(&mut harness, "s1");
    let commands = harness.connect(1, "Un", Role::Member);
    assert!(matches!(
        disk(&commands).as_slice(),
        [DiskChange::Forget(_)]
    ));
    assert!(tiles(&mut harness).iter().all(Option::is_none));

    let mut harness = Harness::new();
    launched_with(&mut harness, "s1");
    listed(&mut harness);
    harness.intent(Intent::RemoveServer(UN));
    let commands = harness.intent(Intent::ConfirmRemoveServer);
    assert!(matches!(
        disk(&commands).as_slice(),
        [DiskChange::Forget(_)]
    ));
    assert_eq!(
        harness
            .model
            .server_photos
            .kept(&"serveur1.example.org".parse().unwrap()),
        None
    );
}

/// F363: the bytes of a former picture that arrive after the server
/// changed it are neither kept nor written; the new one is.
#[test]
fn late_bytes_of_a_former_picture_are_ignored() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    photo_changed(&mut harness, Some("s1"));
    let changed = photo_changed(&mut harness, Some("s2"));
    assert_eq!(
        (cancels(&changed), fetches(&changed)),
        (vec!["s1".to_owned()], vec!["s2".to_owned()])
    );
    assert!(disk(&arrive(&mut harness, "s1")).is_empty());
    assert!(tiles(&mut harness).iter().all(Option::is_none));
    assert!(matches!(
        disk(&arrive(&mut harness, "s2")).as_slice(),
        [DiskChange::Save(..)]
    ));
    assert!(
        tiles(&mut harness)
            .iter()
            .all(|photo| *photo == Some(key("s2")))
    );
}

/// F366: the server turns its picture off live: the tiles show the
/// initials and the file is erased.
#[test]
fn a_picture_disabled_live_goes_back_to_the_initials() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    photo_changed(&mut harness, Some("s1"));
    arrive(&mut harness, "s1");
    assert!(
        tiles(&mut harness)
            .iter()
            .all(|photo| *photo == Some(key("s1")))
    );
    let off = photo_feature(&mut harness, disvoice_protocol::FeatureState::Disabled);
    assert!(matches!(disk(&off).as_slice(), [DiskChange::Forget(_)]));
    assert!(tiles(&mut harness).iter().all(Option::is_none));
}
