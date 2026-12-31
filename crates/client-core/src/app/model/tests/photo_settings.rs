//! What keeps a picture from an avatar (F301, F303, F311, F312, F255):
//! the "Hide profile pictures" setting, pictures disabled by the server,
//! a failed or refused picture, a new identifier; and the "Storage" tab's
//! line.

use crate::state::Role;
use disvoice_protocol::{FeatureState, ProfileEvent, ProfileFeatures, ServerMessage};

use super::member_card::{card, open_card};
use super::photos::{SERVER, arrive, avatar, cancels, fetches, key, picture, pictured, set_avatar};
use super::storage::{panel, read_tab};
use super::{BOB, Harness, ME, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::ProfilePhotos;
use crate::app::model::transfers::TransferEvent;
use crate::app::view::{CheckboxView, ModalView, SettingsView};
use crate::i18n::TransferWhy;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

/// Picture of bob in the members list.
fn bob_photo(harness: &Harness) -> Option<crate::app::PhotoKey> {
    let server = harness.server_view();
    let bob = server
        .members
        .members
        .into_iter()
        .find(|m| m.user == user(BOB));
    bob.and_then(|bob| bob.photo)
}

fn hide_setting(harness: &Harness) -> CheckboxView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => view.hide_photos,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

fn photos_feature(state: FeatureState) -> ServerMessage {
    let features = ProfileFeatures {
        photos: state,
        ..ProfileFeatures::default()
    };
    ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features })
}

fn failed(harness: &mut Harness, id: &str, why: TransferWhy) -> Vec<Command> {
    let event = TransferEvent::PhotoFetchFailed {
        server: SERVER,
        avatar: avatar(id),
        why,
    };
    harness.model.transfer_event(event, &harness.states)
}

/// F301: ticked, every avatar shows initials, nothing is in memory nor
/// asked for, the choice is saved; unticked, the pictures come back.
#[test]
fn hidden_pictures_are_neither_asked_for_nor_shown() {
    let (mut harness, _) = pictured();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let shown = hide_setting(&harness);
    assert!(!shown.on);
    assert_eq!(shown.label, "Masquer les photos");
    let commands = harness.intent(shown.intent.clone());
    let saved = commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.profile_photos),
        _ => None,
    });
    assert_eq!(saved, Some(ProfilePhotos::Hidden));
    assert!(hide_setting(&harness).on);
    assert!(harness.view().photos.is_empty());
    assert_eq!(
        (harness.server_view().me_photo, bob_photo(&harness)),
        (None, None)
    );
    assert!(fetches(&set_avatar(&mut harness, BOB, Some("pb2"))).is_empty());
    let commands = harness.intent(hide_setting(&harness).intent);
    // Two at a time, the next at each arrival.
    assert_eq!(fetches(&commands), ["pa", "pb2"]);
    assert_eq!(fetches(&arrive(&mut harness, "pa", picture(8, 8))), ["pc"]);
}

/// F301: a fetch on its way when the box is ticked stops.
#[test]
fn hiding_stops_the_fetches_on_their_way() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert_eq!(fetches(&set_avatar(&mut harness, BOB, Some("pb"))), ["pb"]);
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let commands = harness.intent(hide_setting(&harness).intent);
    assert_eq!(cancels(&commands), ["pb"]);
    // Bytes arriving late are not kept.
    arrive(&mut harness, "pb", picture(8, 8));
    assert!(harness.view().photos.is_empty());
}

/// F312: pictures disabled by the server leave memory and every avatar
/// shows initials; enabled again, they are asked for anew.
#[test]
fn pictures_disabled_then_enabled_by_the_server() {
    let (mut harness, _) = pictured();
    assert!(fetches(&harness.message(SERVER, photos_feature(FeatureState::Disabled))).is_empty());
    assert!(harness.view().photos.is_empty());
    assert_eq!(
        (harness.server_view().me_photo, bob_photo(&harness)),
        (None, None)
    );
    harness.intent(open_card(BOB));
    assert_eq!(card(&harness).photo, None);
    assert!(fetches(&set_avatar(&mut harness, BOB, Some("pb2"))).is_empty());
    let commands = harness.message(SERVER, photos_feature(FeatureState::Enabled));
    // Two at a time, the next at each arrival.
    assert_eq!(fetches(&commands), ["pa", "pb2"]);
    assert_eq!(fetches(&arrive(&mut harness, "pa", picture(8, 8))), ["pc"]);
}

/// F300: a picture that fails shows initials and is not asked for again
/// before the next session; one lost with its session is.
#[test]
fn a_failed_picture_waits_for_the_next_session() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert_eq!(fetches(&set_avatar(&mut harness, BOB, Some("pb"))), ["pb"]);
    assert!(fetches(&failed(&mut harness, "pb", TransferWhy::Status(404))).is_empty());
    assert_eq!(bob_photo(&harness), None);
    assert_eq!(fetches(&set_avatar(&mut harness, ME, Some("pa"))), ["pa"]);
    // The session ends, and with it the fetch of "pa": not a failure.
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    assert!(fetches(&harness.event(SERVER, ServerEventKind::Status(cut))).is_empty());
    assert!(fetches(&failed(&mut harness, "pa", TransferWhy::Lost)).is_empty());
    assert_eq!(super::photos::back(&mut harness), ["pa", "pb"]);
}

/// F303: a new identifier drops the former picture at once; initials
/// until the new one arrives; no picture, no request.
#[test]
fn a_new_identifier_drops_the_former_picture() {
    let (mut harness, _) = pictured();
    assert_eq!(
        fetches(&set_avatar(&mut harness, BOB, Some("pb2"))),
        ["pb2"]
    );
    assert_eq!(bob_photo(&harness), None);
    let offered = harness.view().photos;
    assert!(offered.iter().all(|(shown, _)| *shown != key("pb")));
    arrive(&mut harness, "pb2", picture(8, 8));
    assert_eq!(bob_photo(&harness), Some(key("pb2")));
    assert!(fetches(&set_avatar(&mut harness, BOB, None)).is_empty());
    assert_eq!(bob_photo(&harness), None);
    assert_eq!(harness.view().photos.len(), 2);
}

/// F311, F303: a picture changed while the card is open shows there once
/// it arrived.
#[test]
fn a_picture_changed_with_the_card_open() {
    let (mut harness, _) = pictured();
    harness.intent(open_card(BOB));
    assert_eq!(card(&harness).photo, Some(key("pb")));
    assert_eq!(
        fetches(&set_avatar(&mut harness, BOB, Some("pb2"))),
        ["pb2"]
    );
    assert_eq!(card(&harness).photo, None);
    arrive(&mut harness, "pb2", picture(8, 8));
    assert_eq!(card(&harness).photo, Some(key("pb2")));
}

/// P3: a picture whose header announces more than a thumbnail may hold,
/// or that is not a still picture, is refused: initials, and not asked
/// for again.
#[test]
fn a_picture_too_large_by_its_header_is_refused() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_avatar(&mut harness, BOB, Some("pb"));
    arrive(&mut harness, "pb", picture(2_000, 10));
    assert_eq!(bob_photo(&harness), None);
    assert!(harness.view().photos.is_empty());
    set_avatar(&mut harness, ME, Some("pa"));
    arrive(&mut harness, "pa", b"GIF89a"[..].into());
    assert_eq!(harness.server_view().me_photo, None);
    let commands = harness.intent(Intent::SelectChannel(super::channel(super::DISCUSSION)));
    assert!(fetches(&commands).is_empty());
}

/// F255: the "Storage" tab shows the weight of the profile pictures, said
/// to be part of the files.
#[test]
fn the_storage_tab_shows_the_profile_pictures() {
    let harness = read_tab();
    let figures = panel(&harness).storage.unwrap().figures.unwrap();
    let line = figures
        .lines
        .iter()
        .find(|line| line.label == "Photos de profil")
        .expect("a line for the pictures");
    assert_eq!(line.value, "2 Mo (déjà comptées dans les fichiers)");
}
