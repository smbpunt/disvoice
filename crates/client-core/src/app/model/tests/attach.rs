//! Files attached to the draft (F234 to F236): prepared outside the model,
//! kept per channel, refused with their reason.

use crate::state::Role;
use crate::state::rights::fixtures::without;
use disvoice_protocol::{ChannelAction, FileLimits, FileSize, MaxFileSize, ServerMessage};
use std::path::PathBuf;

use super::pins::{SERVER, opened};
use super::{ANNONCES, DISCUSSION, Harness, ME, channel, message, message_id};
use crate::app::command::Command;
use crate::app::intent::{Attachable, DraftFileId, FilesIntent, Intent};
use crate::app::model::attach::{PrepareFailure, PrepareFor, PrepareRequest, PreparedFile};
use crate::app::view::DraftFileView;
use crate::files::attach::{Body, LoadError, Loaded, SourceKey};
use crate::files::encode::Conversion;
use crate::files::picture::ImageRefusal;

pub(super) fn attach(names: &[&str]) -> Intent {
    let paths = names
        .iter()
        .map(|name| Attachable::Path(PathBuf::from(name)));
    Intent::Files(FilesIntent::Attach(paths.collect()))
}

pub(super) fn requests(commands: &[Command]) -> Vec<PrepareRequest> {
    commands
        .iter()
        .filter_map(|command| {
            if let Command::PrepareFile(request) = command {
                Some((**request).clone())
            } else {
                None
            }
        })
        .collect()
}

/// What the engine returns once `request` is read: `size` bytes.
pub(super) fn prepared(harness: &mut Harness, request: &PrepareRequest, size: u64) {
    let Attachable::Path(path) = &request.source else {
        panic!("path expected");
    };
    let outcome = match FileSize::new(size) {
        Ok(size) => Ok(Loaded {
            body: Body::Disk {
                path: path.clone(),
                size,
            },
            preview: None,
            key: SourceKey::Path(path.clone()),
            conversion: Conversion::Kept,
        }),
        Err(_) => Err(LoadError::Empty.into()),
    };
    failed(harness, request, outcome);
}

/// What the engine returns once `request` is prepared or refused.
fn failed(
    harness: &mut Harness,
    request: &PrepareRequest,
    outcome: Result<Loaded, PrepareFailure>,
) {
    let done = PreparedFile {
        target: request.target,
        outcome,
    };
    harness.model.file_prepared(done, &harness.states);
}

pub(super) fn files(harness: &Harness) -> Vec<DraftFileView> {
    super::pins::chat(harness).composer.files.draft
}

pub(super) fn notice(harness: &Harness) -> Option<String> {
    harness.view().said().map(str::to_owned)
}

/// The list "Envoyer des fichiers" of every channel changes: am I in it?
pub(super) fn set_files(harness: &mut Harness, listed: bool) {
    set_list(harness, ChannelAction::SendFiles, listed);
}

/// Same, for the list of `action`.
pub(super) fn set_list(harness: &mut Harness, action: ChannelAction, listed: bool) {
    let mut layout = harness.states.servers[&SERVER].channels().to_vec();
    for info in &mut layout {
        let others = without(info.can, &[action]);
        let mine = listed.then_some(action);
        info.can = others.iter().chain(mine).collect();
    }
    let categories = harness.states.servers[&SERVER].categories().to_vec();
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels: layout,
        },
    );
}

#[test]
fn files_are_prepared_outside_the_model_then_shown() {
    let mut harness = opened(Role::Member);
    let commands = harness.intent(attach(&["/docs/a.pdf", "/docs/b.png"]));
    let asked = requests(&commands);
    assert_eq!(asked.len(), 2);
    assert!(
        asked
            .iter()
            .all(|request| matches!(request.target, PrepareFor::Draft { place, .. } if place == (SERVER, channel(ANNONCES))))
    );
    let shown = files(&harness);
    let names: Vec<_> = shown.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["a.pdf", "b.png"]);
    assert!(shown.iter().all(|file| file.detail == "Préparation…"));
    prepared(&mut harness, &asked[0], 2048);
    let shown = files(&harness);
    assert_eq!(
        (shown[0].detail.as_str(), shown[1].detail.as_str()),
        ("2 Ko", "Préparation…")
    );
    assert_eq!(shown[0].remove, "Retirer");
    assert_eq!(notice(&harness), None);
}

#[test]
fn a_sixth_file_is_refused_with_the_spec_text() {
    let mut harness = opened(Role::Member);
    let names = ["/1", "/2", "/3", "/4", "/5", "/6"];
    let commands = harness.intent(attach(&names));
    assert_eq!(requests(&commands).len(), 5);
    assert_eq!(files(&harness).len(), 5);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("5 fichiers au plus par message.")
    );
}

#[test]
fn sizes_are_checked_against_the_server_limit() {
    let mut harness = opened(Role::Member);
    let one_mib = 1024 * 1024;
    let limits = FileLimits {
        max_file_bytes: MaxFileSize::new(one_mib).unwrap_or_else(|error| panic!("{error}")),
    };
    harness.message(SERVER, ServerMessage::FileLimitsChanged { limits });
    let asked = requests(&harness.intent(attach(&["/fits", "/above", "/empty"])));
    // The limit reaches the preparation: it picks the image's format by it.
    assert_eq!(asked[0].max.get(), one_mib);
    prepared(&mut harness, &asked[0], one_mib);
    assert_eq!(notice(&harness), None);
    prepared(&mut harness, &asked[1], one_mib + 1);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Fichier trop volumineux (maximum 1 Mo).")
    );
    prepared(&mut harness, &asked[2], 0);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Fichier vide : il n'est pas joint.")
    );
    let names: Vec<_> = files(&harness).into_iter().map(|file| file.name).collect();
    assert_eq!(names, ["fits"]);
}

#[test]
fn files_are_refused_where_the_channel_does_not_allow_me() {
    let refused = Some("Ce canal n'accepte pas les fichiers.");
    let mut member = opened(Role::Member);
    set_files(&mut member, false);
    assert!(requests(&member.intent(attach(&["/a"]))).is_empty());
    assert_eq!(notice(&member).as_deref(), refused);
    assert!(files(&member).is_empty());

    let mut admin = opened(Role::Admin);
    set_files(&mut admin, true);
    assert_eq!(requests(&admin.intent(attach(&["/a"]))).len(), 1);
    set_files(&mut admin, false);
    assert!(requests(&admin.intent(attach(&["/b"]))).is_empty());
    assert_eq!(notice(&admin).as_deref(), refused);
}

#[test]
fn the_same_path_is_attached_once() {
    let mut harness = opened(Role::Member);
    harness.intent(attach(&["/a.pdf"]));
    assert!(requests(&harness.intent(attach(&["/a.pdf"]))).is_empty());
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Ce fichier est déjà joint.")
    );
}

#[test]
fn files_stay_with_their_channel_and_can_be_removed() {
    let mut harness = opened(Role::Member);
    let asked = requests(&harness.intent(attach(&["/a.pdf", "/b.pdf"])));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(files(&harness).is_empty());
    // Ready while the channel is hidden.
    prepared(&mut harness, &asked[0], 10);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    let shown = files(&harness);
    assert_eq!((shown.len(), shown[0].detail.as_str()), (2, "10 o"));
    assert!(harness.view().reached_by_tab(), "their crosses (F572)");
    harness.intent(Intent::Files(FilesIntent::Remove(shown[0].id)));
    let names: Vec<_> = files(&harness).into_iter().map(|file| file.name).collect();
    assert_eq!(names, ["b.pdf"]);
    // Unknown identifier: nothing happens.
    harness.intent(Intent::Files(FilesIntent::Remove(DraftFileId::default())));
    assert_eq!(files(&harness).len(), 1);
}

#[test]
fn no_file_is_added_while_editing_a_message() {
    let mut harness = opened(Role::Member);
    let mine = message(201, ANNONCES, ME);
    harness.message(SERVER, ServerMessage::MessageCreated { message: mine });
    harness.intent(Intent::StartEdit(message_id(201)));
    assert!(requests(&harness.intent(attach(&["/a"]))).is_empty());
    assert_eq!(
        notice(&harness).as_deref(),
        Some("On ne peut pas ajouter de fichier en modifiant un message.")
    );
}

#[test]
fn an_unreadable_file_is_named_without_the_system_text() {
    let mut harness = opened(Role::Member);
    let asked = requests(&harness.intent(attach(&["/docs/a.pdf"])));
    let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    failed(&mut harness, &asked[0], Err(LoadError::Io(denied).into()));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Impossible de lire « a.pdf ».")
    );
    assert!(files(&harness).is_empty());
}

#[test]
fn a_readable_image_that_cannot_be_prepared_is_refused() {
    let mut harness = opened(Role::Member);
    let asked = requests(&harness.intent(attach(&["/big.png", "/odd.webp"])));
    let too_large = LoadError::Image(ImageRefusal::TooManyPixels);
    failed(&mut harness, &asked[0], Err(too_large.into()));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Image trop grande pour être préparée : « big.png » n'est pas jointe.")
    );
    let encoding = LoadError::Image(ImageRefusal::Encoding);
    failed(&mut harness, &asked[1], Err(encoding.into()));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Impossible de préparer l'image « odd.webp » : elle n'est pas jointe.")
    );
    assert!(files(&harness).is_empty());
}

#[test]
fn the_files_of_a_deleted_channel_are_forgotten() {
    let mut harness = opened(Role::Member);
    let asked = requests(&harness.intent(attach(&["/a"])));
    prepared(&mut harness, &asked[0], 10);
    assert_eq!(files(&harness).len(), 1);
    let PrepareFor::Draft { place, .. } = asked[0].target else {
        panic!("a draft file");
    };
    assert!(harness.model.attached.of(place).is_some());
    let state = &harness.states.servers[&SERVER];
    let kept: Vec<_> = state
        .channels()
        .iter()
        .filter(|info| info.id != place.1)
        .cloned()
        .collect();
    let categories = state.categories().to_vec();
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels: kept,
        },
    );
    assert!(harness.model.attached.of(place).is_none());
}
