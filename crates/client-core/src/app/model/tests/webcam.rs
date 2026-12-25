//! One's own webcam, without a network: from the camera chosen in the launcher
//! to the channel, then changed (F456, F471, F486), and what is refused.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareStopReason, VideoDefinition, VideoEvent,
    VideoRequest, WebcamDefinition,
};

use super::share::{A, in_voice, launcher, share_commands, share_request};
use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{
    Command, Purpose, ShareCommand, ShareRequest, WebcamChoice, WebcamCommand,
};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, WebcamIntent};
use crate::app::model::launcher::CameraTrouble;
use crate::app::model::{ShareEvent, WebcamEvent};
use crate::app::view::{CameraPreviewView, WebcamSendingView};
use crate::media::CameraKey;
use crate::servers::RequestError;

pub(super) const START: ClientMessage = ClientMessage::Video(VideoRequest::StartWebcam);

pub(super) fn stop() -> ClientMessage {
    let user_id = user(ME);
    ClientMessage::Video(VideoRequest::StopWebcam { user_id })
}

fn chosen(camera: &str, definition: VideoDefinition) -> WebcamChoice {
    WebcamChoice {
        camera: CameraKey::new(camera),
        definition: WebcamDefinition::new(definition).unwrap(),
    }
}

/// The camera "front", at the default definition.
fn front() -> WebcamChoice {
    chosen("front", VideoDefinition::P720)
}

pub(super) fn effects(commands: &[Command]) -> Vec<WebcamCommand> {
    let webcam = |command| match command {
        ShareCommand::Webcam(webcam) => Some(webcam),
        _ => None,
    };
    let commands = share_commands(commands);
    commands.into_iter().filter_map(webcam).collect()
}

pub(super) fn act(harness: &mut Harness, action: WebcamIntent) -> Vec<Command> {
    harness.intent(Intent::Webcam(action))
}

/// Click on a camera of the launcher, opened on its tab first if need be.
pub(super) fn choose(harness: &mut Harness, choice: WebcamChoice) -> Vec<Command> {
    launcher(harness, LauncherIntent::Open(LauncherTab::Cameras));
    let WebcamChoice { camera, definition } = choice;
    act(harness, WebcamIntent::Choose { camera, definition })
}

/// To the settings, then "Share".
pub(super) fn share(harness: &mut Harness) -> Vec<Command> {
    let mut commands = launcher(harness, LauncherIntent::Next);
    commands.extend(launcher(harness, LauncherIntent::Share));
    commands
}

/// Closes the launcher.
pub(super) fn close(harness: &mut Harness) -> Vec<Command> {
    launcher(harness, LauncherIntent::Close)
}

/// What the launcher says went wrong.
pub(super) fn problem(harness: &Harness) -> Option<String> {
    harness.view().launcher?.problem
}

pub(super) fn engine(harness: &mut Harness, event: WebcamEvent) -> Vec<Command> {
    let event = ShareEvent::Webcam(event);
    harness.model.share_event(event, &harness.states)
}

fn answer(harness: &mut Harness, turn: u64, result: Result<(), ErrorCode>) -> Vec<Command> {
    let purpose = Purpose::Share(ShareRequest::StartWebcam(turn));
    let result = result.map_err(RequestError::Rejected);
    let model = &mut harness.model;
    model.request_answered(A, purpose, result, &harness.states)
}

pub(super) fn started() -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStarted {
        user_id: user(ME),
        channel_id: channel(SALON),
    })
}

pub(super) fn stopped(reason: ShareStopReason) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: user(ME),
        channel_id: channel(SALON),
        reason,
    })
}

/// "front" seen in the launcher.
pub(super) fn previewed(harness: &mut Harness) {
    choose(harness, front());
    engine(harness, WebcamEvent::PreviewOpened(Ok(())));
}

/// "front" films for the channel.
pub(super) fn filming(harness: &mut Harness) {
    previewed(harness);
    share(harness);
    harness.message(A, started());
    let commands = answer(harness, harness.model.webcam.turn, Ok(()));
    assert_eq!(effects(&commands), [WebcamCommand::Begin(A)]);
}

pub(super) fn state(harness: &Harness) -> (CameraPreviewView, WebcamSendingView, bool) {
    let webcam = harness.view().webcam;
    (webcam.preview, webcam.sending, webcam.can_share)
}

/// F486: from the choice to the channel: nothing is told to the server before
/// "Share", and the camera only reaches the session once it has accepted.
#[test]
fn a_camera_is_announced_at_share_only() {
    let mut harness = in_voice(Role::Member);
    let commands = choose(&mut harness, front());
    assert_eq!(effects(&commands), [WebcamCommand::Preview(front())]);
    assert_eq!(share_request(&commands), None);
    let opening = (CameraPreviewView::Opening, WebcamSendingView::Off, false);
    assert_eq!(state(&harness), opening);
    assert!(share(&mut harness).is_empty(), "no image");
    assert!(engine(&mut harness, WebcamEvent::PreviewOpened(Ok(()))).is_empty());
    let open = (CameraPreviewView::Open, WebcamSendingView::Off, true);
    assert_eq!(state(&harness), open);
    // Chosen again: it is not opened again.
    assert!(choose(&mut harness, front()).is_empty());

    let commands = share(&mut harness);
    assert_eq!(effects(&commands), [WebcamCommand::Announce]);
    let start = Some((START, ShareRequest::StartWebcam(1)));
    assert_eq!(share_request(&commands), start);
    let starting = (CameraPreviewView::Off, WebcamSendingView::Starting, false);
    assert_eq!(state(&harness), starting);
    harness.message(A, started());
    let commands = answer(&mut harness, 1, Ok(()));
    assert_eq!(effects(&commands), [WebcamCommand::Begin(A)]);
    let on = (CameraPreviewView::Off, WebcamSendingView::On, false);
    assert_eq!(state(&harness), on);

    let commands = act(&mut harness, WebcamIntent::Stop);
    assert_eq!(effects(&commands), [WebcamCommand::Stop]);
    let request = Some((stop(), ShareRequest::StopWebcam));
    assert_eq!(share_request(&commands), request);
    assert_eq!(state(&harness).1, WebcamSendingView::Off);
    assert!(act(&mut harness, WebcamIntent::Stop).is_empty());
}

/// F486: a camera that is not sent has nowhere to go outside voice: the launcher
/// does not even open.
#[test]
fn a_camera_without_a_channel_to_film_for_is_not_opened() {
    let mut harness = Harness::new();
    assert!(choose(&mut harness, front()).is_empty());
    let notice = harness.view().notice;
    let join = "Rejoignez un canal vocal pour partager";
    assert_eq!(notice.as_deref(), Some(join));
    assert!(harness.view().launcher.is_none());
}

/// F469, F470: refusal in plain words; the camera is released.
#[test]
fn a_refused_webcam_releases_its_camera() {
    for (code, notice) in [
        (
            ErrorCode::WebcamLimitReached,
            "Webcam refusée : ce canal a déjà toutes ses webcams",
        ),
        (
            ErrorCode::Forbidden,
            "Webcam refusée : le droit de ce canal ne vous le permet pas",
        ),
    ] {
        let mut harness = in_voice(Role::Member);
        previewed(&mut harness);
        share(&mut harness);
        let commands = answer(&mut harness, 1, Err(code));
        assert_eq!(effects(&commands), [WebcamCommand::Stop]);
        assert_eq!(share_request(&commands), None, "the server knows");
        assert_eq!(harness.view().notice.as_deref(), Some(notice));
        assert_eq!(state(&harness).1, WebcamSendingView::Off);
    }
}

/// F449: a camera that does not open says why in the launcher, and can be
/// chosen again.
#[test]
fn a_camera_that_does_not_open_is_explained() {
    let mut harness = in_voice(Role::Member);
    choose(&mut harness, front());
    let trouble = CameraTrouble::Other("réglage inconnu".into());
    engine(&mut harness, WebcamEvent::PreviewOpened(Err(trouble)));
    let text = "Caméra impossible à ouvrir : réglage inconnu";
    assert_eq!(problem(&harness).as_deref(), Some(text));
    let commands = choose(&mut harness, front());
    assert_eq!(effects(&commands), [WebcamCommand::Preview(front())]);
}

/// F456: another camera replaces the one that films at "Share" only; if it
/// fails, the first one goes on and the message says so. One change at a time.
#[test]
fn another_camera_replaces_the_one_that_films_at_share_only() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    let back = chosen("back", VideoDefinition::P480);
    let commands = choose(&mut harness, back.clone());
    assert_eq!(effects(&commands), [WebcamCommand::Preview(back.clone())]);
    engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
    let both = (CameraPreviewView::Open, WebcamSendingView::On, true);
    assert_eq!(state(&harness), both);

    let commands = share(&mut harness);
    assert_eq!(effects(&commands), [WebcamCommand::Replace]);
    assert_eq!(share_request(&commands), None, "still the same webcam");
    assert_eq!(state(&harness).1, WebcamSendingView::Changing);
    let refused = WebcamEvent::ChangeRefused("caméra débranchée".into());
    assert!(engine(&mut harness, refused).is_empty());
    let notice = "Changement impossible, votre webcam continue comme avant : caméra débranchée";
    assert_eq!(harness.view().notice.as_deref(), Some(notice));
    assert_eq!(state(&harness).1, WebcamSendingView::On);

    // The first camera is still the one that films: chosen, it is shared.
    choose(&mut harness, front());
    assert_eq!(state(&harness).0, CameraPreviewView::Shared);
    choose(&mut harness, back.clone());
    engine(&mut harness, WebcamEvent::PreviewOpened(Ok(())));
    share(&mut harness);
    assert!(engine(&mut harness, WebcamEvent::Changed).is_empty());
    choose(&mut harness, back);
    assert_eq!(state(&harness).0, CameraPreviewView::Shared);
}

/// F456, F486: the camera that films, chosen again in the launcher: same
/// capture, never a second opening; another definition is asked of it at
/// "Share", and closing the launcher does not turn it off.
#[test]
fn the_camera_that_films_is_shown_in_the_launcher_without_opening_it_again() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    assert!(choose(&mut harness, front()).is_empty());
    let shared = (CameraPreviewView::Shared, WebcamSendingView::On, true);
    assert_eq!(state(&harness), shared);
    assert!(close(&mut harness).is_empty());
    let closed = (CameraPreviewView::Off, WebcamSendingView::On, false);
    assert_eq!(state(&harness), closed);

    let better = chosen("front", VideoDefinition::P1080);
    assert!(choose(&mut harness, better.clone()).is_empty());
    let commands = share(&mut harness);
    let retune = WebcamCommand::Retune(better.definition);
    assert_eq!(effects(&commands), std::slice::from_ref(&retune));
    // F456: refused, the previous setting stays the one of the webcam.
    engine(
        &mut harness,
        WebcamEvent::ChangeRefused("réglage refusé".into()),
    );
    choose(&mut harness, better);
    let commands = share(&mut harness);
    assert_eq!(effects(&commands), [retune], "not kept: asked again");
    engine(&mut harness, WebcamEvent::Changed);
    choose(&mut harness, front());
    assert!(!share(&mut harness).is_empty());
}

/// Turned off then on again at once: the answers of the first turn, still on
/// their way, do not touch the second one.
#[test]
fn the_answers_of_the_previous_turn_do_not_touch_the_next_one() {
    let mut harness = in_voice(Role::Member);
    previewed(&mut harness);
    share(&mut harness);
    act(&mut harness, WebcamIntent::Stop);
    previewed(&mut harness);
    share(&mut harness);

    harness.message(A, started());
    assert!(answer(&mut harness, 1, Ok(())).is_empty());
    let own = harness.message(A, stopped(ShareStopReason::Stopped));
    assert!(effects(&own).is_empty(), "that of the first turn");
    assert!(answer(&mut harness, 1, Err(ErrorCode::InvalidState)).is_empty());
    assert_eq!(state(&harness).1, WebcamSendingView::Starting);
    let commands = answer(&mut harness, 2, Ok(()));
    assert_eq!(effects(&commands), [WebcamCommand::Begin(A)]);
}
