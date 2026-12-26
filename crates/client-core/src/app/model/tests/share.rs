//! Outgoing screen share, without a network: share states, displayed refusals
//! (limit, right), closed source, share without sound, image too heavy,
//! unavailability by system, stop by an admin, voice left.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareEnd, ShareInfo, ShareSource,
    ShareStopReason,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, ShareIntent};
use crate::app::model::{LauncherEvent, ShareEvent};
use crate::media::{PickRequest, SendState, ShareSupport, SourceEnd, UnavailableReason};
use std::time::Duration;

use crate::servers::{
    ConnectionStatus, RequestError, RetryCause, ServerEventKind, ServerId, VoiceStatus,
};

pub(super) const A: ServerId = ServerId(1);

/// Connected to "Alpha", in the room, voice link established, sharing
/// possible.
pub(super) fn in_voice(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness
        .model
        .set_share_support(ShareSupport::Available, true);
    harness.model.set_cameras_here(true);
    harness.connect(1, "Alpha", role);
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let linked = VoiceStatus::Connected(channel(SALON));
    harness.event(A, ServerEventKind::Voice(linked));
    harness
}

/// Share request among the effects.
pub(super) fn share_request(commands: &[Command]) -> Option<(ClientMessage, ShareRequest)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message,
            purpose: Purpose::Share(why),
            ..
        } => Some((message.clone(), *why)),
        _ => None,
    })
}

/// Effects of the share chain among the effects.
pub(super) fn share_commands(commands: &[Command]) -> Vec<ShareCommand> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Share(share) => Some(share.clone()),
            _ => None,
        })
        .collect()
}

/// Share announced by the server.
pub(super) fn started(id: u64, audio: ShareAudio) -> ServerMessage {
    ServerMessage::ShareStarted {
        share: ShareInfo {
            user_id: user(id),
            channel_id: channel(SALON),
            source: ShareSource::Screen,
            audio,
        },
    }
}

/// Action on the launcher.
pub(super) fn launcher(harness: &mut Harness, action: LauncherIntent) -> Vec<Command> {
    harness.intent(Intent::Launcher(action))
}

/// Answer of the engine to the launcher.
pub(super) fn answered(harness: &mut Harness, event: LauncherEvent) -> Vec<Command> {
    let event = ShareEvent::Launcher(event);
    harness.model.share_event(event, &harness.states)
}

/// From the button to the announcement: launcher, system picker, source open,
/// settings, "Share".
pub(super) fn announce(harness: &mut Harness, audio: ShareAudio) -> Vec<Command> {
    assert!(launcher(harness, LauncherIntent::Open(LauncherTab::Screens)).is_empty());
    assert!(answered(harness, LauncherEvent::Listed(None)).is_empty());
    let commands = launcher(harness, LauncherIntent::PickInSystem);
    assert!(matches!(
        share_commands(&commands).as_slice(),
        [ShareCommand::Open {
            request: PickRequest::System(Some(ShareSource::Screen)),
            ..
        }]
    ));
    let opened = LauncherEvent::Opened(Ok((ShareSource::Screen, audio)));
    assert!(answered(harness, opened).is_empty(), "not announced yet");
    assert!(launcher(harness, LauncherIntent::Next).is_empty());
    launcher(harness, LauncherIntent::Share)
}

/// Share announced and accepted.
pub(super) fn go_live(harness: &mut Harness, audio: ShareAudio) {
    announce(harness, audio);
    accepted(harness, audio);
}

/// The server accepts the share announced.
pub(super) fn accepted(harness: &mut Harness, audio: ShareAudio) {
    let commands = harness.model.request_answered(
        A,
        Purpose::Share(ShareRequest::Start),
        Ok(()),
        &harness.states,
    );
    assert_eq!(share_commands(&commands), [ShareCommand::Begin(A)]);
    harness.message(A, started(ME, audio));
}

/// F117: from the button to the permanent indicator, then "Stop".
#[test]
fn sharing_goes_from_the_button_to_the_permanent_indicator() {
    let mut harness = in_voice(Role::Member);
    let button = harness.view().share.button.expect("button in voice");
    let open = Intent::Launcher(LauncherIntent::Open(LauncherTab::Screens));
    assert_eq!(button.intent, Some(open.clone()));

    let commands = announce(&mut harness, ShareAudio::WithAudio);
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    };
    assert_eq!(share_request(&commands), Some((start, ShareRequest::Start)));
    let sending = harness.view().share.sending.expect("indicateur");
    assert_eq!(
        (sending.label.as_str(), sending.live),
        ("Annonce du partage…", false)
    );

    harness.model.request_answered(
        A,
        Purpose::Share(ShareRequest::Start),
        Ok(()),
        &harness.states,
    );
    let view = harness.view();
    let sending = view.share.sending.expect("indicateur");
    assert_eq!(sending.label, "Vous partagez votre écran");
    assert!(sending.live && sending.silent.is_none() && sending.error.is_none());
    let menu = Intent::Launcher(LauncherIntent::ToggleMenu);
    assert_eq!(view.share.button.expect("button").intent, Some(menu));

    let commands = harness.intent(Intent::Share(ShareIntent::Stop));
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let stop = own_stop(ShareEnd::Requested);
    assert_eq!(share_request(&commands), Some((stop, ShareRequest::Stop)));
    assert!(harness.view().share.sending.is_none());
}

/// F118, F119: server refusal in plain words; the source is dropped.
#[test]
fn refusals_are_readable() {
    let cases = [
        (
            ErrorCode::ShareLimitReached,
            "Partage refusé : trois partages sont déjà en cours dans ce canal",
        ),
        (
            ErrorCode::Forbidden,
            "Partage refusé : le droit de partager de ce canal ne vous le permet pas",
        ),
        (
            ErrorCode::InvalidState,
            "Partage refusé : rejoignez d'abord le canal vocal, ou arrêtez votre partage en cours",
        ),
    ];
    for (code, notice) in cases {
        let mut harness = in_voice(Role::Member);
        announce(&mut harness, ShareAudio::WithAudio);
        let commands = harness.model.request_answered(
            A,
            Purpose::Share(ShareRequest::Start),
            Err(RequestError::Rejected(code)),
            &harness.states,
        );
        assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
        let view = harness.view();
        assert_eq!(view.notice.as_deref(), Some(notice));
        assert!(view.share.sending.is_none());
        // It opens the launcher again.
        let open = Intent::Launcher(LauncherIntent::Open(LauncherTab::Screens));
        assert_eq!(view.share.button.expect("button").intent, Some(open));
    }
}

/// F122: share without sound, told to the sharer and to the others.
#[test]
fn a_silent_share_is_announced_and_shown() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::Silent);
    let view = harness.view();
    let sending = view.share.sending.expect("indicateur");
    assert!(
        sending
            .silent
            .is_some_and(|text| text.starts_with("Sans son"))
    );
    let item = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .and_then(|item| item.shares.into_iter().next())
        .expect("listed share");
    assert!(item.silent && !item.can_watch && !item.can_stop);
    assert_eq!(item.label, "Vous partagez votre écran");
}

fn own_stop(reason: ShareEnd) -> ClientMessage {
    let user_id = user(ME);
    ClientMessage::StopShare { user_id, reason }
}

/// F124, F555: the source that ends stops the share, announced to the server
/// with what the others are to know, and says why in plain words.
#[test]
fn a_source_that_ends_stops_and_announces_the_share() {
    let closed = "La fenêtre partagée s'est fermée : partage arrêté";
    let gone = "La capture s'est arrêtée : partage arrêté";
    for (why, told, notice) in [
        (SourceEnd::Closed, ShareEnd::SourceClosed, closed),
        (SourceEnd::Interrupted, ShareEnd::Requested, gone),
    ] {
        let mut harness = in_voice(Role::Member);
        go_live(&mut harness, ShareAudio::WithAudio);
        let ended = ShareEvent::SourceEnded(why);
        let commands = harness.model.share_event(ended, &harness.states);
        assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
        let expected = Some((own_stop(told), ShareRequest::Stop));
        assert_eq!(share_request(&commands), expected);
        let view = harness.view();
        assert!(view.share.sending.is_none());
        assert_eq!(view.notice.as_deref(), Some(notice));
    }
}

/// F117: the chain could not link the announced source; the share is
/// removed from the server and the failure said.
#[test]
fn a_share_that_cannot_begin_is_withdrawn_and_explained() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let failed = ShareEvent::BeginFailed("liaison vidéo impossible".into());
    let commands = harness.model.share_event(failed, &harness.states);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let stop = own_stop(ShareEnd::Requested);
    assert_eq!(share_request(&commands), Some((stop, ShareRequest::Stop)));
    let view = harness.view();
    assert!(view.share.sending.is_none());
    let notice = "Partage interrompu : liaison vidéo impossible";
    assert_eq!(view.notice.as_deref(), Some(notice));
}

/// F125: image too heavy for the ceiling, said in plain words.
#[test]
fn a_share_too_large_for_the_cap_is_explained() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let too_large = ShareEvent::SendState(SendState::TooLargeForCap);
    harness.model.share_event(too_large, &harness.states);
    let error = harness
        .view()
        .share
        .sending
        .and_then(|sending| sending.error);
    assert!(error.is_some_and(|error| error.contains("(8 Mbit/s)")));
    let sending = ShareEvent::SendState(SendState::Sending);
    harness.model.share_event(sending, &harness.states);
    assert!(
        harness
            .view()
            .share
            .sending
            .expect("indicateur")
            .error
            .is_none()
    );
}

/// F124: stopped by an admin; the sharer is notified.
#[test]
fn an_admin_stop_is_announced_to_the_sharer() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(ME),
        channel_id: channel(SALON),
        reason: ShareStopReason::StoppedByAdmin,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let view = harness.view();
    assert!(view.share.sending.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("Un admin de « Alpha » a arrêté votre partage d'écran")
    );
}

/// Leaving voice closes the `screen` session and clears everything, as soon as the
/// voice link confirms it.
#[test]
fn leaving_voice_closes_everything() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    harness.intent(Intent::LeaveVoice);
    let commands = harness.event(A, ServerEventKind::Voice(VoiceStatus::Left));
    assert_eq!(share_commands(&commands), [ShareCommand::Close]);
    let view = harness.view();
    assert!(view.share.sending.is_none() && view.share.button.is_none());
}

/// Voice link dropped, place kept: the share stops and the server
/// is notified, otherwise it would stay announced without an image.
#[test]
fn a_dropped_voice_link_stops_the_share_on_the_server_too() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    let commands = harness.event(A, ServerEventKind::Voice(dropped));
    assert_eq!(
        share_commands(&commands),
        [ShareCommand::StopSending, ShareCommand::Close]
    );
    assert!(matches!(
        share_request(&commands),
        Some((ClientMessage::StopShare { .. }, ShareRequest::Stop))
    ));
}

/// F129: system without share: button unavailable with its reason,
/// "Watch" absent without a decoder.
#[test]
fn unavailability_is_shown_with_its_reason() {
    let mut harness = in_voice(Role::Member);
    let too_old = UnavailableReason::SystemTooOld {
        minimum: "macOS 14",
    };
    harness
        .model
        .set_share_support(ShareSupport::Unavailable(too_old), false);
    harness.model.set_cameras_here(false);
    let button = harness.view().share.button.expect("button in voice");
    assert_eq!(button.intent, None);
    assert_eq!(
        button.hint,
        "Partage d'écran indisponible : il faut macOS 14 ou plus"
    );
    let open = LauncherIntent::Open(LauncherTab::Screens);
    assert!(launcher(&mut harness, open).is_empty());
    assert!(harness.view().launcher.is_none());

    harness.message(A, started(super::BOB, ShareAudio::WithAudio));
    let item = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find_map(|item| item.shares.into_iter().next())
        .expect("Bob's listed share");
    assert!(!item.can_watch);
}

/// F119: the share is no longer allowed, stop received even before the `ack` of
/// `start_share`: the open source is dropped (it was not yet
/// linked), the sharer is notified, and the late `ack` relaunches nothing.
#[test]
fn a_stop_before_the_ack_releases_the_source() {
    let mut harness = in_voice(Role::Member);
    announce(&mut harness, ShareAudio::WithAudio);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(ME),
        channel_id: channel(SALON),
        reason: ShareStopReason::NotAllowed,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Le partage d'écran n'est plus permis dans ce canal")
    );
    let late = harness.model.request_answered(
        A,
        Purpose::Share(ShareRequest::Start),
        Ok(()),
        &harness.states,
    );
    assert!(share_commands(&late).is_empty());
    assert!(harness.view().share.sending.is_none());
}

/// Network cut during a share: everything closes without asking to stop
/// the unreachable server (no "Share stop impossible").
#[test]
fn a_network_cut_closes_the_share_without_asking_the_server() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    let commands = harness.event(A, ServerEventKind::Status(cut));
    assert_eq!(share_commands(&commands), [ShareCommand::Close]);
    assert!(share_request(&commands).is_none());
    assert!(harness.view().share.sending.is_none());
}
