//! "Cameras" tab of the launcher, without a network: names alone (F453), the
//! access given by the system (F449), the definition (F454), and what releases
//! the camera (F486).

use crate::state::Role;
use disvoice_protocol::{VideoDefinition, VideoEvent, VideoLimits, WebcamDefinition};

use super::Harness;
use super::launcher::{settings, shown, tiles};
use super::share::{A, answered, in_voice, launcher, share_request};
use super::webcam::{close, effects, engine, filming, previewed, problem, share, state};
use crate::app::command::{Command, WebcamChoice, WebcamCommand};
use crate::app::intent::{DesktopIntent, Intent, LauncherIntent, LauncherTab, WebcamIntent};
use crate::app::model::launcher::CameraTrouble;
use crate::app::model::{LauncherEvent, WebcamEvent};
use crate::app::view::{
    CameraPreviewView, LauncherBodyView, LauncherPreviewView, WebcamSendingView,
};
use crate::media::{CameraAccess, CameraError, CameraKey, CameraOption, VideoId};

fn camera(key: &str, name: &str) -> CameraOption {
    CameraOption {
        key: CameraKey::new(key),
        name: name.into(),
    }
}

/// Launcher open on its cameras, two of them plugged in.
fn cameras(access: CameraAccess) -> Harness {
    let mut harness = in_voice(Role::Member);
    let commands = launcher(&mut harness, LauncherIntent::Open(LauncherTab::Cameras));
    assert!(commands.is_empty(), "nothing is opened");
    assert!(harness.model.launcher_needs(&harness.states).cameras);
    list_cameras(&mut harness, access);
    harness
}

pub(super) fn list_cameras(harness: &mut Harness, access: CameraAccess) {
    let list = vec![camera("front", "Façade"), camera("back", "Dos")];
    assert!(answered(harness, LauncherEvent::Cameras(list, access)).is_empty());
}

fn choice(camera: &str, definition: VideoDefinition) -> WebcamChoice {
    WebcamChoice {
        camera: CameraKey::new(camera),
        definition: WebcamDefinition::new(definition).unwrap(),
    }
}

/// F453, F486: the tab opened reads the names, and lights no camera: only a
/// click on one of them does.
#[test]
fn the_tab_lists_names_and_lights_no_camera() {
    let mut harness = cameras(CameraAccess::NotAsked);
    let offered = tiles(&harness);
    let names: Vec<_> = offered.iter().map(|tile| tile.name.as_str()).collect();
    assert_eq!(names, ["Façade", "Dos"]);
    assert!(offered.iter().all(|tile| !tile.chosen && !tile.drawable));
    assert_eq!(state(&harness).0, CameraPreviewView::Off);
    let needs = harness.model.launcher_needs(&harness.states);
    assert!(needs.cameras && needs.preview.is_none() && needs.sources.is_none());

    let commands = harness.intent(offered[1].intent.clone());
    let back = choice("back", VideoDefinition::P720);
    assert_eq!(effects(&commands), [WebcamCommand::Preview(back)]);
    assert!(tiles(&harness)[1].chosen);
    assert!(shown(&harness).forward.intent.is_none(), "no image yet");
    engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
    let me = super::user(super::ME);
    let seen = LauncherPreviewView::Video(VideoId::webcam(me));
    assert_eq!(shown(&harness).preview, seen);
    assert!(shown(&harness).forward.intent.is_some());

    let none = LauncherEvent::Cameras(Vec::new(), CameraAccess::Granted);
    answered(&mut harness, none);
    let text = LauncherBodyView::Text("Aucune caméra branchée.".into());
    assert_eq!(shown(&harness).body, text);
}

/// F449: the access refused is said before any click, with the button of the
/// settings; never asked, the first click will ask; read again when the user
/// comes back to Disvoice.
#[test]
fn the_access_to_the_camera_is_explained() {
    let notice = |harness: &Harness| match shown(harness).body {
        LauncherBodyView::Sources { notice, .. } => notice,
        other => panic!("cameras expected: {other:?}"),
    };
    let mut harness = cameras(CameraAccess::NotAsked);
    let asked = "Au premier clic sur une caméra, le système vous demandera l'accès.";
    assert_eq!(notice(&harness).as_deref(), Some(asked));
    assert!(shown(&harness).camera_settings.is_none());

    list_cameras(&mut harness, CameraAccess::Denied);
    assert!(notice(&harness).expect("said").contains("refuse"));
    let button = shown(&harness).camera_settings.expect("button");
    assert_eq!(button.label, "Ouvrir les réglages du système");
    let commands = harness.intent(button.intent.expect("active"));
    assert_eq!(effects(&commands), [WebcamCommand::OpenSettings]);

    let commands = harness.intent(Intent::Desktop(DesktopIntent::Foreground(true)));
    assert_eq!(effects(&commands), [WebcamCommand::List]);
    list_cameras(&mut harness, CameraAccess::Granted);
    assert_eq!(notice(&harness), None);
    assert!(shown(&harness).camera_settings.is_none());
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    assert!(
        harness
            .intent(Intent::Desktop(DesktopIntent::Foreground(true)))
            .is_empty()
    );
}

/// F449: the system asks at the first click: what it was told is read again once
/// the camera is open or refused, so that the launcher no longer says that it
/// will ask.
#[test]
fn the_access_is_read_again_after_the_first_click() {
    for (access, reads) in [
        (CameraAccess::NotAsked, vec![WebcamCommand::List]),
        (CameraAccess::Denied, vec![WebcamCommand::List]),
        (CameraAccess::Granted, Vec::new()),
    ] {
        for result in [Ok(()), Err(CameraTrouble::Refused(CameraError::Denied))] {
            let mut harness = cameras(access);
            harness.intent(tiles(&harness)[0].intent.clone());
            let commands = engine(&mut harness, WebcamEvent::PreviewOpened(result));
            assert_eq!(effects(&commands), reads, "{access:?}");
        }
    }
}

/// F449: each reason a camera does not open has its own words; the button of
/// the settings comes with a refusal, even where the system only says it at
/// the opening (Windows).
#[test]
fn each_reason_a_camera_does_not_open_has_its_message() {
    for (error, reason, button) in [
        (
            CameraError::Denied,
            "l'accès à la caméra est refusé dans les réglages du système",
            true,
        ),
        (
            CameraError::Busy,
            "elle est déjà prise par une autre application",
            false,
        ),
        (CameraError::Gone, "elle n'est plus branchée", false),
    ] {
        let mut harness = cameras(CameraAccess::Granted);
        harness.intent(tiles(&harness)[0].intent.clone());
        let refused = CameraTrouble::Refused(error);
        engine(&mut harness, WebcamEvent::PreviewOpened(Err(refused)));
        let text = format!("Caméra impossible à ouvrir : {reason}");
        assert_eq!(problem(&harness), Some(text));
        assert_eq!(shown(&harness).camera_settings.is_some(), button);
        assert_eq!(state(&harness).0, CameraPreviewView::Off);
        assert!(!tiles(&harness)[0].chosen);
        // Chosen again: the message goes.
        harness.intent(tiles(&harness)[0].intent.clone());
        assert_eq!(problem(&harness), None);
    }
}

/// F454: the definition is kept, and brought down by the limit of the server;
/// another one opens the same camera again, still for the preview alone.
#[test]
fn the_definition_of_the_camera_is_kept_under_the_limit() {
    let mut harness = cameras(CameraAccess::Granted);
    harness.intent(tiles(&harness)[0].intent.clone());
    engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
    launcher(&mut harness, LauncherIntent::Next);
    let view = settings(&harness);
    assert_eq!(view.name, "Façade");
    assert!(view.sound.is_none());
    assert_eq!(view.selects.len(), 1);
    assert_eq!(view.selects[0].value, "720p");
    assert_eq!(view.selects[0].options.len(), WebcamDefinition::ALL.len());

    let full = choice("front", VideoDefinition::P1080);
    let set = LauncherIntent::SetWebcamDefinition(full.definition);
    let commands = launcher(&mut harness, set.clone());
    assert!(matches!(commands[0], Command::SaveInterface(_)));
    assert_eq!(effects(&commands), [WebcamCommand::Preview(full.clone())]);
    assert_eq!(share_request(&commands), None);
    assert_eq!(harness.model.interface.video.webcam, full.definition);
    assert_eq!(settings(&harness).selects[0].value, "1080p");
    assert!(shown(&harness).forward.intent.is_none(), "not seen yet");

    let lowest = choice("back", VideoDefinition::P480);
    let limits = VideoLimits {
        webcam_definition: lowest.definition,
        ..VideoLimits::default()
    };
    let changed = VideoEvent::VideoLimitsChanged { limits };
    let changed = disvoice_protocol::ServerMessage::Video(changed);
    harness.message(A, changed);
    assert_eq!(settings(&harness).selects[0].options.len(), 1);
    assert!(launcher(&mut harness, set).is_empty(), "above the limit");
    launcher(&mut harness, LauncherIntent::Back);
    let commands = harness.intent(tiles(&harness)[1].intent.clone());
    assert_eq!(effects(&commands), [WebcamCommand::Preview(lowest)]);
    let kept = harness.model.interface.video.webcam;
    assert_eq!(kept, full.definition, "not forgotten");
}

/// F486: another tab, or a screen chosen: the camera of the preview, open or
/// still opening, is released at once.
#[test]
fn another_tab_releases_the_camera() {
    for open in [false, true] {
        for tab in [LauncherTab::Screens, LauncherTab::Windows] {
            let mut harness = cameras(CameraAccess::Granted);
            harness.intent(tiles(&harness)[0].intent.clone());
            if open {
                engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
                launcher(&mut harness, LauncherIntent::Next);
            }
            let commands = launcher(&mut harness, LauncherIntent::ShowTab(tab));
            assert_eq!(effects(&commands), [WebcamCommand::EndPreview]);
            assert_eq!(share_request(&commands), None);
            assert_eq!(state(&harness).0, CameraPreviewView::Off);
            // Its answer, or a click, arriving too late.
            engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
            assert_eq!(state(&harness).0, CameraPreviewView::Off);
            let late = WebcamIntent::Choose {
                camera: CameraKey::new("front"),
                definition: WebcamDefinition::DEFAULT,
            };
            assert!(harness.intent(Intent::Webcam(late)).is_empty());
        }
    }
}

/// F453, F486: the camera that already films for the channel is shown as soon
/// as its tab opens, without being opened again; leaving the tab does not turn
/// it off.
#[test]
fn the_camera_that_films_is_shown_when_its_tab_opens() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    let on = (CameraPreviewView::Shared, WebcamSendingView::On, true);
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Cameras));
    list_cameras(&mut harness, CameraAccess::Granted);
    assert_eq!(state(&harness), on);
    assert!(tiles(&harness)[0].chosen);
    let commands = launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    assert!(commands.is_empty());
    assert_eq!(state(&harness).1, WebcamSendingView::On);
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Cameras));
    assert_eq!(state(&harness), on);
    // Shared as it is: the launcher closes, nothing changes.
    assert!(share(&mut harness).is_empty());
    assert!(harness.view().launcher.is_none());
    assert_eq!(state(&harness).1, WebcamSendingView::On);
}

/// Closed then opened again, the launcher shows no camera.
#[test]
fn a_camera_is_never_shown_again_by_itself() {
    let mut harness = in_voice(Role::Member);
    previewed(&mut harness);
    assert_eq!(effects(&close(&mut harness)), [WebcamCommand::EndPreview]);
    let commands = launcher(&mut harness, LauncherIntent::Open(LauncherTab::Cameras));
    assert!(commands.is_empty());
    list_cameras(&mut harness, CameraAccess::Granted);
    assert!(tiles(&harness).iter().all(|tile| !tile.chosen));
}
