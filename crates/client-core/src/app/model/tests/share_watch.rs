//! Partage regardé, sans réseau : un seul à la fois, bascule, refus puis
//! nouvelle demande, session perdue puis reprise, arrêt par un admin,
//! plein écran, volume du partage enregistré.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareStopReason,
};

use super::share::{A, in_voice, share_commands, share_request, started};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent, Slider};
use crate::app::model::ShareEvent;
use crate::app::model::share::MAX_RETRIES;
use crate::servers::{RequestError, ServerEventKind, VoiceStatus};

/// Troisième participant, qui partage aussi.
pub(super) const CAROLE: u64 = 3;

/// Quatrième participant.
const DAVE: u64 = 4;

/// Dans le salon, Bob et Carole partagent.
pub(super) fn two_shares() -> Harness {
    let mut harness = in_voice(Role::Member);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    harness.message(A, started(CAROLE, ShareAudio::Silent));
    harness
}

pub(super) fn watch_answer(
    harness: &mut Harness,
    sharer: u64,
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let purpose = Purpose::Share(ShareRequest::Watch(user(sharer)));
    harness
        .model
        .request_answered(A, purpose, result, &harness.states)
}

/// Demande et acceptation du partage de `sharer`.
pub(super) fn watch(harness: &mut Harness, sharer: u64) {
    let commands = harness.intent(Intent::Share(ShareIntent::Watch(user(sharer))));
    let request = ShareCommand::RequestWatch {
        server: A,
        sharer: user(sharer),
    };
    assert_eq!(share_commands(&commands), [request]);
    let commands = watch_answer(harness, sharer, Ok(()));
    let view = ShareCommand::View {
        server: A,
        sharer: user(sharer),
    };
    assert_eq!(share_commands(&commands), [view]);
}

/// F120 : un seul partage regardé ; regarder un autre le remplace.
#[test]
fn one_share_is_watched_at_a_time() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let viewer = harness.view().share.viewer.expect("partage regardé");
    assert_eq!(
        (viewer.title.as_str(), viewer.status),
        ("Écran de bob", None)
    );
    // Le même : rien à refaire.
    assert!(
        harness
            .intent(Intent::Share(ShareIntent::Watch(user(BOB))))
            .is_empty()
    );

    watch(&mut harness, CAROLE);
    let view = harness.view();
    let viewer = view.share.viewer.expect("partage regardé");
    assert_eq!(viewer.sharer, user(CAROLE));
    assert_eq!(viewer.status.as_deref(), Some("Sans son"));
    let salon = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    let watched: Vec<_> = salon.shares.iter().filter(|item| item.watching).collect();
    assert_eq!(watched.len(), 1);
    assert_eq!(watched[0].sharer, user(CAROLE));
    assert!(
        salon
            .shares
            .iter()
            .all(|item| item.can_watch && !item.can_stop)
    );
}

/// Refus de regarder : l'ancien partage reprend, puis une nouvelle
/// demande passe.
#[test]
fn a_refused_watch_resumes_the_previous_share_then_a_new_one_works() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Share(ShareIntent::Watch(user(CAROLE))));
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, CAROLE, refused);
    let resumed = ShareCommand::View {
        server: A,
        sharer: user(BOB),
    };
    assert_eq!(share_commands(&commands), [resumed]);
    let view = harness.view();
    assert_eq!(
        view.notice.as_deref(),
        Some("Impossible de regarder ce partage : ce partage s'est arrêté")
    );
    assert_eq!(view.share.viewer.expect("repris").sharer, user(BOB));

    watch(&mut harness, CAROLE);
    assert_eq!(
        harness.view().share.viewer.expect("regardé").sharer,
        user(CAROLE)
    );
}

/// Refus sans partage précédent : plus rien de regardé.
#[test]
fn a_refused_first_watch_shows_nothing() {
    let mut harness = two_shares();
    harness.intent(Intent::Share(ShareIntent::Watch(user(BOB))));
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    let commands = watch_answer(&mut harness, BOB, refused);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewer.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("Impossible de regarder ce partage : rejoignez le canal vocal de ce partage")
    );
}

/// Session `screen` perdue : le partage regardé est redemandé, au plus
/// trois fois d'affilée ; une session établie remet le compte à zéro.
#[test]
fn a_lost_session_is_resumed_a_few_times() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    for _ in 0..2 {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        let again = ShareCommand::RequestWatch {
            server: A,
            sharer: user(BOB),
        };
        assert_eq!(share_commands(&commands), [again]);
        let viewer = harness.view().share.viewer.expect("en reprise");
        assert_eq!(viewer.status.as_deref(), Some("Demande de l'image…"));
        watch_answer(&mut harness, BOB, Ok(()));
    }
    harness
        .model
        .share_event(ShareEvent::SessionUp, &harness.states);
    for _ in 0..MAX_RETRIES {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        assert_eq!(share_commands(&commands).len(), 1);
    }
    let commands = harness
        .model
        .share_event(ShareEvent::SessionLost, &harness.states);
    let unwatch = (ClientMessage::UnwatchShare, ShareRequest::Unwatch);
    assert_eq!(share_request(&commands), Some(unwatch));
    let view = harness.view();
    assert!(view.share.viewer.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("Partage regardé interrompu : liaison vidéo perdue")
    );
}

/// F124 : arrêté par un admin, le spectateur le voit ; plein écran
/// quitté avec lui.
#[test]
fn an_admin_stop_is_seen_by_the_viewer() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Share(ShareIntent::ToggleFullscreen));
    assert!(
        harness
            .view()
            .share
            .viewer
            .expect("regardé")
            .place
            .fullscreen()
    );
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::StoppedByAdmin,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewer.is_none() && !harness.model.share.viewer.fullscreen());
    // Témoin : rien d'affiché, seulement le son (F136).
    assert_eq!(view.notice, None);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Cue(crate::audio::CueKind::ShareStoppedByAdmin)
    )));
}

/// F124 : un admin voit « Arrêter » sur le partage d'un autre.
#[test]
fn an_admin_can_stop_another_share() {
    let mut harness = in_voice(Role::Admin);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    let commands = harness.intent(Intent::Share(ShareIntent::StopOther(user(BOB))));
    let stop = ClientMessage::StopShare { user_id: user(BOB) };
    assert_eq!(
        share_request(&commands),
        Some((stop, ShareRequest::StopOther))
    );
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let purpose = Purpose::Share(ShareRequest::StopOther);
    harness
        .model
        .request_answered(A, purpose, refused, &harness.states);
    assert!(
        harness
            .view()
            .notice
            .is_some_and(|notice| notice.starts_with("Arrêt du partage impossible"))
    );
}

/// F123 : le volume du partage se règle depuis le partage regardé et
/// s'enregistre avec les réglages audio.
#[test]
fn the_share_volume_is_saved() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::Slide(Slider::ShareVolume, 4));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    assert_eq!(prefs.audio.share_volume.percent(), 50);
    let volume = harness.view().share.viewer.expect("regardé").volume;
    assert_eq!((volume.value.as_str(), volume.permille), ("50 %", 250));
    assert_eq!(volume.lit, 5);
}

/// Bascule rapide : Bob regarde Carole, demande un autre partage puis un
/// troisième aussitôt arrêté. Le serveur accepte le premier, refuse le
/// second : c'est le premier, que le serveur envoie, qui s'affiche.
#[test]
fn a_quick_switch_refused_resumes_what_the_server_sends() {
    let mut harness = two_shares();
    harness.message(A, started(DAVE, ShareAudio::WithAudio));
    watch(&mut harness, CAROLE);
    harness.intent(Intent::Share(ShareIntent::Watch(user(BOB))));
    harness.intent(Intent::Share(ShareIntent::Watch(user(DAVE))));
    assert!(share_commands(&watch_answer(&mut harness, BOB, Ok(()))).is_empty());
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, DAVE, refused);
    let shown = ShareCommand::View {
        server: A,
        sharer: user(BOB),
    };
    assert_eq!(share_commands(&commands), [shown]);
}

/// « Regarder » n'est proposé qu'une fois la liaison vocale établie.
#[test]
fn watching_needs_an_established_voice_link() {
    let mut harness = two_shares();
    let can_watch = |harness: &Harness| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .flat_map(|item| item.shares)
            .any(|share| share.can_watch)
    };
    assert!(can_watch(&harness));
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    harness.event(A, ServerEventKind::Voice(dropped));
    assert!(!can_watch(&harness));
}
