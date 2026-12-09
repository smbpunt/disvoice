//! Icônes du micro et du casque : mes boutons (F139), l'état de chaque
//! participant (F140), le libellé sans volume (F141), et l'état annoncé au
//! serveur d'après mes boutons.

use disvoice_protocol::{
    Role, SelfVoice, ServerMessage, ServerMute, VoiceJoinReason, VoiceLeaveReason,
};

use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::intent::{Intent, Slider};
use crate::app::view::{IconTone, ParticipantIcon, ParticipantView, VoiceIcon};
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);

const MIC_CORAL: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::MicOff,
    tone: IconTone::SelfMuted,
};
const HEADPHONE_CORAL: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::HeadphoneOff,
    tone: IconTone::SelfMuted,
};
const MIC_RED: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::MicOff,
    tone: IconTone::Danger,
};

fn connected() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness
}

fn participant(harness: &Harness, nickname: &str) -> Option<ParticipantView> {
    harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .flat_map(|channel| channel.participants)
        .find(|participant| participant.name == nickname)
}

fn icons(harness: &Harness, nickname: &str) -> Vec<ParticipantIcon> {
    participant(harness, nickname).expect("participant").icons
}

fn self_voice(harness: &mut Harness, user_id: u64, state: SelfVoice) {
    harness.message(
        SERVER,
        ServerMessage::SelfVoiceChanged {
            user_id: user(user_id),
            channel_id: channel(SALON),
            state,
        },
    );
}

fn server_mute(harness: &mut Harness, user_id: u64, state: ServerMute) {
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(user_id),
            state,
        },
    );
}

fn arrives(harness: &mut Harness, user_id: u64, self_voice: SelfVoice, server_mute: ServerMute) {
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            user_id: user(user_id),
            channel_id: channel(SALON),
            server_mute,
            self_voice,
            reason: VoiceJoinReason::Joined,
        },
    );
}

/// F140 : chaque cas, mis à jour en direct, coupure par un admin comprise
/// (le micro rouge remplace le micro corail et s'ajoute au casque corail).
#[test]
fn participant_icons_follow_each_case_live() {
    let mut harness = connected();
    assert_eq!(icons(&harness, "bob"), []);
    self_voice(&mut harness, BOB, SelfVoice::Muted);
    assert_eq!(icons(&harness, "bob"), [MIC_CORAL]);
    self_voice(&mut harness, BOB, SelfVoice::Deafened);
    assert_eq!(icons(&harness, "bob"), [HEADPHONE_CORAL]);
    server_mute(&mut harness, BOB, ServerMute::Muted);
    assert_eq!(icons(&harness, "bob"), [HEADPHONE_CORAL, MIC_RED]);
    self_voice(&mut harness, BOB, SelfVoice::Muted);
    assert_eq!(icons(&harness, "bob"), [MIC_RED]);
    self_voice(&mut harness, BOB, SelfVoice::Open);
    assert_eq!(icons(&harness, "bob"), [MIC_RED]);
    server_mute(&mut harness, BOB, ServerMute::Unmuted);
    assert_eq!(icons(&harness, "bob"), []);
}

/// F140 : l'état est montré dès l'arrivée dans le canal, le mien compris.
#[test]
fn participant_icons_are_shown_on_arrival() {
    let mut harness = connected();
    let left = ServerMessage::VoiceLeft {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: VoiceLeaveReason::Left,
    };
    harness.message(SERVER, left.clone());
    arrives(&mut harness, BOB, SelfVoice::Muted, ServerMute::Unmuted);
    assert_eq!(icons(&harness, "bob"), [MIC_CORAL]);
    harness.message(SERVER, left);
    arrives(&mut harness, BOB, SelfVoice::Deafened, ServerMute::Muted);
    assert_eq!(icons(&harness, "bob"), [HEADPHONE_CORAL, MIC_RED]);

    harness.intent(Intent::JoinVoice(channel(SALON)));
    arrives(&mut harness, ME, SelfVoice::Muted, ServerMute::Muted);
    assert_eq!(icons(&harness, "alice"), [MIC_RED]);
}

/// F141 : le volume local n'est plus à côté du nom ; « (vous) » reste.
#[test]
fn participant_label_has_no_volume() {
    let mut harness = connected();
    harness.intent(Intent::OpenUser(user(BOB)));
    // Le quart de la barre du volume de Bob : 50 %.
    harness.intent(super::slide(Slider::UserVolume(user(BOB)), 250));
    harness.intent(Intent::Cancel);
    let address = harness.model.slot(SERVER).unwrap().saved.address.clone();
    assert_ne!(
        harness.model.prefs.volume(&address, user(BOB)).percent(),
        100
    );
    assert_eq!(participant(&harness, "bob").expect("bob").label, "bob");

    harness.intent(Intent::JoinVoice(channel(SALON)));
    arrives(&mut harness, ME, SelfVoice::Open, ServerMute::Unmuted);
    assert_eq!(
        participant(&harness, "alice").expect("moi").label,
        "alice (vous)"
    );
}

fn buttons(harness: &Harness) -> (VoiceIcon, VoiceIcon, bool, bool) {
    let controls = harness.view().controls;
    (
        controls.mic_icon,
        controls.deafen_icon,
        controls.mic_muted,
        controls.deafened,
    )
}

/// F139 : icône barrée (fond rouge) quand c'est coupé ; casque coupé, le
/// micro s'affiche aussi barré. L'état annoncé au serveur suit (F140).
#[test]
fn my_buttons_show_crossed_icons() {
    use VoiceIcon::{HeadphoneOff, Headphones, Mic, MicOff};
    let mut harness = connected();
    assert_eq!(buttons(&harness), (Mic, Headphones, false, false));
    assert_eq!(harness.model.self_voice(), SelfVoice::Open);
    harness.intent(Intent::ToggleMic);
    assert_eq!(buttons(&harness), (MicOff, Headphones, true, false));
    assert_eq!(harness.model.self_voice(), SelfVoice::Muted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(buttons(&harness), (MicOff, HeadphoneOff, true, true));
    assert_eq!(harness.model.self_voice(), SelfVoice::Deafened);
    harness.intent(Intent::ToggleDeafen);
    harness.intent(Intent::ToggleMic);
    assert_eq!(buttons(&harness), (Mic, Headphones, false, false));
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(buttons(&harness), (MicOff, HeadphoneOff, true, true));
    assert_eq!(harness.model.self_voice(), SelfVoice::Deafened);
}

/// F139 : micro coupé par un admin, icône barrée et bouton inactif, que
/// mon casque soit ouvert ou coupé.
#[test]
fn my_microphone_is_crossed_when_an_admin_mutes_it() {
    use VoiceIcon::{HeadphoneOff, Headphones, MicOff};
    let mut harness = connected();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    arrives(&mut harness, ME, SelfVoice::Open, ServerMute::Unmuted);
    server_mute(&mut harness, ME, ServerMute::Muted);
    assert_eq!(buttons(&harness), (MicOff, Headphones, true, false));
    assert!(harness.view().controls.server_muted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(buttons(&harness), (MicOff, HeadphoneOff, true, true));
    // Le bouton micro inactif ne change pas l'état annoncé.
    harness.intent(Intent::ToggleMic);
    assert_eq!(harness.model.self_voice(), SelfVoice::Deafened);
}
