//! Partage d'écran émis, sans réseau : états du partage, refus affichés
//! (limite, droit), source fermée, partage sans son, image trop lourde,
//! indisponibilité par système, arrêt par un admin, vocal quitté.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareInfo, ShareSource,
    ShareStopReason,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::ShareEvent;
use crate::media::{SendState, ShareSupport, UnavailableReason};
use std::time::Duration;

use crate::servers::{
    ConnectionStatus, RequestError, RetryCause, ServerEventKind, ServerId, VoiceStatus,
};

pub(super) const A: ServerId = ServerId(1);

/// Connecté à « Alpha », dans le salon, liaison vocale établie, partage
/// possible.
pub(super) fn in_voice(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness
        .model
        .set_share_support(ShareSupport::Available, true);
    harness.connect(1, "Alpha", role);
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let linked = VoiceStatus::Connected(channel(SALON));
    harness.event(A, ServerEventKind::Voice(linked));
    harness
}

/// Requête du partage parmi les effets.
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

/// Effets de la chaîne de partage parmi les effets.
pub(super) fn share_commands(commands: &[Command]) -> Vec<ShareCommand> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Share(share) => Some(share.clone()),
            _ => None,
        })
        .collect()
}

/// Partage annoncé par le serveur.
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

/// « Partager » jusqu'à l'annonce : sélecteur du système, source ouverte.
fn announce(harness: &mut Harness, audio: ShareAudio) -> Vec<Command> {
    let commands = harness.intent(Intent::Share(ShareIntent::Open));
    assert_eq!(share_commands(&commands), [ShareCommand::ListSources]);
    let commands = harness
        .model
        .share_event(ShareEvent::Listed(None), &harness.states);
    assert!(commands.is_empty());
    let commands = harness.intent(Intent::Share(ShareIntent::OpenSystemPicker));
    assert!(matches!(
        share_commands(&commands).as_slice(),
        [ShareCommand::Open { choice: None, .. }]
    ));
    let opened = ShareEvent::Opened(Ok((ShareSource::Screen, audio)));
    harness.model.share_event(opened, &harness.states)
}

/// Partage annoncé et accepté.
fn go_live(harness: &mut Harness, audio: ShareAudio) {
    announce(harness, audio);
    let commands = harness.model.request_answered(
        A,
        Purpose::Share(ShareRequest::Start),
        Ok(()),
        &harness.states,
    );
    assert_eq!(share_commands(&commands), [ShareCommand::Begin(A)]);
    harness.message(A, started(ME, audio));
}

/// F117 : du bouton à l'indicateur permanent, puis « Arrêter ».
#[test]
fn sharing_goes_from_the_button_to_the_permanent_indicator() {
    let mut harness = in_voice(Role::Member);
    let button = harness.view().share.button.expect("bouton dans le vocal");
    assert!(button.enabled);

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
    assert!(!view.share.button.expect("bouton").enabled);

    let commands = harness.intent(Intent::Share(ShareIntent::Stop));
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let stop = ClientMessage::StopShare { user_id: user(ME) };
    assert_eq!(share_request(&commands), Some((stop, ShareRequest::Stop)));
    assert!(harness.view().share.sending.is_none());
}

/// F118, F119 : refus du serveur en clair ; la source est lâchée.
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
        assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
        let view = harness.view();
        assert_eq!(view.notice.as_deref(), Some(notice));
        assert!(view.share.sending.is_none() && view.share.button.expect("bouton").enabled);
    }
}

/// F122 : partage sans son, dit au partageur et aux autres.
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
        .expect("partage listé");
    assert!(item.silent && !item.can_watch && !item.can_stop);
    assert_eq!(item.label, "Vous partagez votre écran");
}

/// F124 : la source fermée arrête le partage, annoncé au serveur.
#[test]
fn a_source_that_ends_stops_and_announces_the_share() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let commands = harness
        .model
        .share_event(ShareEvent::SourceEnded, &harness.states);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let stop = ClientMessage::StopShare { user_id: user(ME) };
    assert_eq!(share_request(&commands), Some((stop, ShareRequest::Stop)));
    let view = harness.view();
    assert!(view.share.sending.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("La source partagée s'est fermée : partage arrêté")
    );
}

/// F117 : la chaîne n'a pas pu relier la source annoncée ; le partage est
/// retiré du serveur et l'échec dit.
#[test]
fn a_share_that_cannot_begin_is_withdrawn_and_explained() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    let failed = ShareEvent::BeginFailed("liaison vidéo impossible".into());
    let commands = harness.model.share_event(failed, &harness.states);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    let stop = ClientMessage::StopShare { user_id: user(ME) };
    assert_eq!(share_request(&commands), Some((stop, ShareRequest::Stop)));
    let view = harness.view();
    assert!(view.share.sending.is_none());
    let notice = "Partage interrompu : liaison vidéo impossible";
    assert_eq!(view.notice.as_deref(), Some(notice));
}

/// F125 : image trop lourde pour le plafond, dite en clair.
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

/// F124 : arrêté par un admin ; le partageur est prévenu.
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

/// Quitter le vocal ferme la session `screen` et efface tout, dès que la
/// liaison vocale le confirme.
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

/// Liaison vocale tombée, place gardée : le partage s'arrête et le serveur
/// en est prévenu, sans quoi il resterait annoncé sans image.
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

/// F129 : système sans partage : bouton indisponible avec sa raison,
/// « Regarder » absent sans décodeur.
#[test]
fn unavailability_is_shown_with_its_reason() {
    let mut harness = in_voice(Role::Member);
    let too_old = UnavailableReason::SystemTooOld {
        minimum: "macOS 14",
    };
    harness
        .model
        .set_share_support(ShareSupport::Unavailable(too_old), false);
    let button = harness.view().share.button.expect("bouton dans le vocal");
    assert!(!button.enabled);
    assert_eq!(
        button.hint,
        "Partage d'écran indisponible : il faut macOS 14 ou plus"
    );
    assert!(harness.intent(Intent::Share(ShareIntent::Open)).is_empty());
    assert!(harness.view().share.picker.is_none());

    harness.message(A, started(super::BOB, ShareAudio::WithAudio));
    let item = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find_map(|item| item.shares.into_iter().next())
        .expect("partage de Bob listé");
    assert!(!item.can_watch);
}

/// F119 : le partage n'est plus permis, arrêt reçu avant même l'`ack` de
/// `start_share` : la source ouverte est lâchée (elle n'était pas encore
/// reliée), le partageur est prévenu, et l'`ack` tardif ne relance rien.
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
    assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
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

/// Réseau coupé pendant un partage : tout se ferme sans demander l'arrêt
/// au serveur injoignable (pas de « Arrêt du partage impossible »).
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
