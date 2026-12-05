//! Vocal : rejoindre et quitter, un seul canal actif (F07), qui parle
//! (F25), micro et casque (F21), débit du canal (F26), volumes par serveur
//! (F24), état de la liaison.

use std::time::Duration;

use disvoice_protocol::{
    Bitrate, ChannelKind, ClientMessage, ErrorCode, Role, ServerMessage, SpeakingState,
};

use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab, Slider, Step};
use crate::app::model::voice::{Seat, VoiceMove, cue_for};
use crate::app::view::{ModalView, SettingsView, VoiceLinkView};
use crate::audio::{CueKind, MicTestAction, MicTestPhase, MuteState, UserVolume};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, VoiceStatus};

const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);

/// Deux serveurs connectés, le premier affiché.
fn two_servers() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.connect(2, "Bravo", Role::Member);
    harness.intent(Intent::SelectServer(A));
    harness
}

fn joined(commands: &[Command]) -> Option<(ServerId, u64)> {
    commands.iter().find_map(|command| match command {
        Command::JoinVoice { server, channel } => Some((*server, channel.get())),
        _ => None,
    })
}

fn speaking_request(commands: &[Command]) -> Option<(ServerId, SpeakingState)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            server,
            message: ClientMessage::SetSpeaking { state },
            ..
        } => Some((*server, *state)),
        _ => None,
    })
}

/// F07 : rejoindre un canal d'un autre serveur remplace le canal actif,
/// indiqué dans la barre vocale et sur l'icône du serveur.
#[test]
fn one_voice_channel_across_servers() {
    let mut harness = two_servers();
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(joined(&commands), Some((A, SALON)));
    let view = harness.view();
    let bar = view.voice.expect("barre vocale");
    assert_eq!((bar.server, bar.place.as_str()), (A, "salon / Alpha"));
    assert_eq!(bar.link, VoiceLinkView::Connecting);
    assert!(view.servers[0].in_voice && !view.servers[1].in_voice);
    // Le même canal n'est pas rejoint deux fois.
    assert_eq!(
        joined(&harness.intent(Intent::JoinVoice(channel(SALON)))),
        None
    );

    harness.intent(Intent::SelectServer(B));
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(joined(&commands), Some((B, SALON)));
    let view = harness.view();
    assert_eq!(view.voice.expect("barre vocale").server, B);
    assert!(!view.servers[0].in_voice && view.servers[1].in_voice);
    let salon = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    assert!(salon.in_voice && salon.selected);

    // Le son de départ part avant que la chaîne audio ne s'arrête (F58).
    assert!(matches!(
        harness.intent(Intent::LeaveVoice).as_slice(),
        [Command::Cue(CueKind::Left), Command::LeaveVoice]
    ));
    assert!(harness.view().voice.is_none());
    assert!(harness.intent(Intent::LeaveVoice).is_empty());
}

/// F58 : quel son pour quel mouvement, règle pure.
#[test]
fn cue_rule_table() {
    let (me, bob, salon, other) = (user(ME), user(BOB), channel(SALON), channel(9));
    let seat = Some(Seat { me, channel: salon });
    let arrived = |user, channel| VoiceMove::Arrived { user, channel };
    let departed = |user, channel| VoiceMove::Departed { user, channel };
    let table = [
        (VoiceMove::OwnJoin, None, Some(CueKind::Joined)),
        (VoiceMove::OwnLeave, seat, Some(CueKind::Left)),
        (arrived(bob, salon), seat, Some(CueKind::Joined)),
        (departed(bob, salon), seat, Some(CueKind::Left)),
        // Pas de son pour un autre canal, ni hors du vocal de ce serveur.
        (arrived(bob, other), seat, None),
        (departed(bob, other), seat, None),
        (arrived(bob, salon), None, None),
        (departed(bob, salon), None, None),
        // Ma propre présence diffusée (dont le retour automatique après
        // une coupure) : seul mon geste compte.
        (arrived(me, salon), seat, None),
        (departed(me, salon), seat, None),
    ];
    for (movement, seat, expected) in table {
        assert_eq!(cue_for(movement, seat), expected, "{movement:?} {seat:?}");
    }
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

/// F58 : les présences diffusées par les serveurs donnent un son seulement
/// pour mon canal vocal du serveur où je suis.
#[test]
fn cues_follow_my_voice_channel() {
    let mut harness = two_servers();
    let joined = |user, channel_id| ServerMessage::VoiceJoined {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id: super::user(user),
        channel_id: channel(channel_id),
        self_voice: disvoice_protocol::SelfVoice::Open,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    assert!(cues(&harness.message(A, joined(BOB, SALON))).is_empty());
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(cues(&commands), [CueKind::Joined]);
    assert!(cues(&harness.message(A, joined(ME, SALON))).is_empty());
    assert_eq!(
        cues(&harness.message(A, joined(3, SALON))),
        [CueKind::Joined]
    );
    assert!(cues(&harness.message(B, joined(3, SALON))).is_empty());
    let left = ServerMessage::VoiceLeft {
        user_id: user(3),
        channel_id: channel(SALON),
        reason: disvoice_protocol::VoiceLeaveReason::Left,
    };
    assert_eq!(cues(&harness.message(A, left)), [CueKind::Left]);
}

/// Un canal texte ne se rejoint pas.
#[test]
fn text_channels_are_not_joined() {
    let mut harness = two_servers();
    assert!(
        harness
            .intent(Intent::JoinVoice(channel(super::DISCUSSION)))
            .is_empty()
    );
}

/// État de la liaison : connexion, connecté, reconnexion (F08), refus.
#[test]
fn voice_link_state_is_visible() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let link = |harness: &Harness| harness.view().voice.map(|bar| bar.link);
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(link(&harness), Some(VoiceLinkView::Connected));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Interrupted(channel(SALON))),
    );
    assert_eq!(link(&harness), Some(VoiceLinkView::Reconnecting));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Refused(channel(SALON), ErrorCode::NotFound)),
    );
    assert!(
        harness
            .view()
            .notice
            .unwrap()
            .contains("Canal vocal refusé")
    );
}

/// Échecs vocaux répétés, serveur joignable : audio injoignable affiché
/// jusqu'au retour de la session ; une reconnexion au serveur garde son
/// propre texte.
#[test]
fn unreachable_audio_is_explained() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let bar = |harness: &Harness| harness.view().voice.map(|bar| (bar.link, bar.status));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Unreachable(channel(SALON))),
    );
    assert_eq!(
        bar(&harness),
        Some((
            VoiceLinkView::Unreachable,
            "Audio injoignable : vérifiez l'adresse audio du serveur".to_owned()
        ))
    );
    harness.event(
        A,
        ServerEventKind::Status(ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: Duration::from_secs(1),
            cause: RetryCause::Lost,
        }),
    );
    assert_eq!(
        bar(&harness),
        Some((
            VoiceLinkView::Reconnecting,
            "Reconnexion au vocal…".to_owned()
        ))
    );
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(
        bar(&harness),
        Some((VoiceLinkView::Connected, "Vocal connecté".to_owned()))
    );
}

/// F25 : les participants qui parlent sont signalés.
#[test]
fn who_is_speaking() {
    let mut harness = two_servers();
    harness.message(
        A,
        ServerMessage::SpeakingChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state: SpeakingState::Speaking,
        },
    );
    let participants = |harness: &Harness| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .find(|item| item.id == channel(SALON))
            .expect("salon")
            .participants
    };
    let bob = &participants(&harness)[0];
    assert!(bob.speaking && !bob.me && bob.name == "bob");
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: user(ME),
            channel_id: channel(SALON),
            self_voice: disvoice_protocol::SelfVoice::Open,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    assert!(
        participants(&harness)
            .iter()
            .any(|participant| participant.me)
    );
}

/// F25 : l'activation vocale locale est annoncée au serveur du vocal actif,
/// et de nouveau une fois la liaison établie ; hors du vocal, rien.
#[test]
fn own_speaking_is_announced() {
    let mut harness = two_servers();
    let states = std::mem::take(&mut harness.states);
    assert!(
        harness
            .model
            .speaking_changed(SpeakingState::Speaking, &states)
            .is_empty()
    );
    harness.states = states;
    harness.model.speaking = SpeakingState::Silent;

    harness.intent(Intent::JoinVoice(channel(SALON)));
    let commands = harness
        .model
        .speaking_changed(SpeakingState::Speaking, &harness.states);
    assert_eq!(
        speaking_request(&commands),
        Some((A, SpeakingState::Speaking))
    );
    let commands = harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(
        speaking_request(&commands),
        Some((A, SpeakingState::Speaking))
    );
}

/// F21 : le casque coupé coupe aussi le micro, et le rouvrir rend l'état
/// du micro d'avant.
#[test]
fn microphone_and_headphones() {
    let mut harness = two_servers();
    let mute = |harness: &Harness| harness.model.prefs.audio.mute;
    let commands = harness.intent(Intent::ToggleMic);
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(mute(&harness), MuteState::MicMuted);
    harness.intent(Intent::ToggleDeafen);
    let controls = harness.view().controls;
    assert!(controls.deafened && controls.mic_muted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(mute(&harness), MuteState::MicMuted);
    harness.intent(Intent::ToggleMic);
    harness.intent(Intent::ToggleDeafen);
    harness.intent(Intent::ToggleMic);
    assert_eq!(mute(&harness), MuteState::Open);
    let controls = harness.view().controls;
    assert!(!controls.deafened && !controls.mic_muted);
}

/// La chaîne audio ne tourne qu'en vocal (ou pendant le test du micro),
/// au débit du canal, mis à jour quand un admin le change (F26).
#[test]
fn audio_follows_the_voice_channel_and_its_bitrate() {
    let mut harness = two_servers();
    assert_eq!(harness.model.audio_plan(&harness.states), None);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.bitrate, Bitrate::DEFAULT);
    let state = &harness.states.servers[&A];
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(SALON) {
            info.kind = ChannelKind::Voice {
                share: disvoice_protocol::SharePolicy::Everyone,
                bitrate: Bitrate::from_kbps(96).unwrap(),
            };
        }
    }
    let categories = state.categories().to_vec();
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.bitrate.kbps(), 96);
    harness.intent(Intent::LeaveVoice);
    assert_eq!(harness.model.audio_plan(&harness.states), None);
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.audio_plan(&harness.states).is_some());
}

/// F24 : volume réglé sur la fiche d'un participant, propre à son serveur.
#[test]
fn user_volume_is_kept_per_server() {
    let mut harness = two_servers();
    harness.intent(Intent::OpenUser(user(BOB)));
    let Some(ModalView::User(card)) = harness.view().modal else {
        panic!("fiche attendue");
    };
    assert_eq!(card.nickname, "bob");
    let slider = Slider::UserVolume(user(BOB));
    assert_eq!(card.volume.expect("volume").value, "100 %");
    let commands = harness.intent(Intent::Slide(slider, 250));
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    harness.intent(Intent::Nudge(slider, Step::Up));
    let a = harness.model.slot(A).unwrap().saved.address.clone();
    let b = harness.model.slot(B).unwrap().saved.address.clone();
    assert_eq!(harness.model.prefs.volume(&a, user(BOB)).percent(), 60);
    assert_eq!(
        harness.model.prefs.volume(&b, user(BOB)),
        UserVolume::NORMAL
    );
    harness.intent(Intent::Cancel);

    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&user(BOB)].percent(), 60);
    harness.intent(Intent::SelectServer(B));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert!(plan.settings.user_volumes.is_empty());
    // Sa propre fiche n'a pas de volume.
    harness.intent(Intent::OpenUser(user(ME)));
    let Some(ModalView::User(card)) = harness.view().modal else {
        panic!("fiche attendue");
    };
    assert!(card.volume.is_none());
}

fn cancels_the_mic_test(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::MicTest(MicTestAction::Cancel)))
}

fn mic_test_intent(harness: &Harness) -> Intent {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => audio.mic_test.intent,
            other => panic!("onglet audio attendu, reçu {other:?}"),
        },
        other => panic!("réglages attendus, reçu {other:?}"),
    }
}

/// F127 : en vocal, la chaîne audio continue après les réglages ; quitter
/// l'onglet audio (fermeture ou autre onglet) arrête donc le test, et le
/// bouton suit l'étape réelle publiée par la chaîne.
#[test]
fn leaving_the_audio_tab_stops_the_mic_test_while_in_voice() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::OpenSettings);
    // Sans test en cours, rien à arrêter.
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Logs));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    harness.intent(Intent::StartMicTest);
    harness.model.mic_test_changed(MicTestPhase::Recording);
    assert!(cancels_the_mic_test(&harness.intent(Intent::Cancel)));
    assert!(harness.view().modal.is_none());
    assert!(harness.model.audio_plan(&harness.states).is_some(), "vocal");

    // Rouverts avant que la chaîne ait publié la fin : l'étape réelle.
    harness.intent(Intent::OpenSettings);
    assert_eq!(mic_test_intent(&harness), Intent::StopMicTest);
    harness.model.mic_test_changed(MicTestPhase::Idle);
    assert_eq!(mic_test_intent(&harness), Intent::StartMicTest);

    harness.model.mic_test_changed(MicTestPhase::Playing);
    let commands = harness.intent(Intent::ShowSettingsTab(SettingsTab::Identity));
    assert!(cancels_the_mic_test(&commands));
    harness.model.mic_test_changed(MicTestPhase::Idle);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert!(!cancels_the_mic_test(&harness.intent(Intent::Cancel)));
}
