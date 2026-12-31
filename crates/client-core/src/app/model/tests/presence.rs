//! My status (F284 to F291): chosen by hand, status of the moment with the
//! automatic "Away", readings of the system wanted only when the rule can
//! change something, status menu, "Do not disturb" and the sounds.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    MentionSet, OnlineUser, ProfileEvent, ServerMessage, Status, VoiceJoinReason,
};

use super::alerts::{A, cues, in_salon, notice, role, voice_joined};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::intent::{Intent, ProfileIntent};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::model::alerts::cue_allowed;
use crate::audio::{CueKind, CueSwitches, MuteState};
use crate::presence::{
    AutoAway, AwaySettings, IdleReading, SessionState, VoicePresence, effective,
};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, StopReason};

const ONE: ServerId = ServerId(1);
const TWO: ServerId = ServerId(2);

/// Idle for `minutes`, screen on.
fn idle(minutes: u64) -> IdleReading {
    IdleReading::Available {
        idle: Duration::from_secs(minutes * 60),
        session: SessionState::Active,
    }
}

fn reconnecting() -> ConnectionStatus {
    ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    }
}

/// Connected to one server, on a system with an idle source.
fn connected() -> Harness {
    let mut harness = Harness::new();
    harness.model.set_idle_supported(true);
    harness.connect(1, "Un", Role::Member);
    harness
}

fn choose(harness: &mut Harness, status: Status) {
    harness.intent(Intent::Profile(ProfileIntent::ChooseStatus(status)));
}

/// The reading of the system, as the engine hands it over.
fn read(harness: &mut Harness, reading: IdleReading) {
    harness.model.idle_read(reading, &harness.states);
}

fn status_now(harness: &Harness) -> Status {
    harness.model.status_now(&harness.states)
}

fn wants_idle(harness: &mut Harness) -> bool {
    harness.model.follow_idle(&harness.states)
}

/// F291: every interface sound is silent in "Do not disturb", whatever
/// the other settings; the other statuses leave the rule of F138 as it
/// was.
#[test]
fn every_cue_is_silent_in_do_not_disturb() {
    for kind in CueKind::ALL {
        for mute in [MuteState::Open, MuteState::MicMuted, MuteState::Deafened] {
            let mut switches = CueSwitches::default();
            assert!(
                !cue_allowed(kind, &switches, mute, Status::DoNotDisturb),
                "{kind:?} {mute:?}"
            );
            for status in [Status::Online, Status::Away, Status::Invisible] {
                assert_eq!(
                    cue_allowed(kind, &switches, mute, status),
                    mute.plays() || kind.plays_when_deafened(),
                    "{kind:?} {mute:?} {status:?}"
                );
                switches.flip_enabled();
                assert!(!cue_allowed(kind, &switches, mute, status));
                switches.flip_enabled();
            }
        }
    }
}

/// F291: in "Do not disturb", the banner of an admin action stays, its
/// sound does not ring; the sounds of the voice channel and of my own
/// toggles are silent too; back "Online", they ring again.
#[test]
fn banners_stay_and_sounds_go_in_do_not_disturb() {
    let mut harness = in_salon(Role::Member);
    choose(&mut harness, Status::DoNotDisturb);
    let promoted = harness.message(A, role(ME, Role::Admin));
    assert!(cues(&promoted).is_empty());
    assert!(notice(&harness).is_some(), "the banner stays");
    let arrival = harness.message(A, voice_joined(3, SALON, VoiceJoinReason::Joined));
    assert!(cues(&arrival).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleMic)).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleDeafen)).is_empty());
    assert!(cues(&harness.intent(Intent::LeaveVoice)).is_empty());
    choose(&mut harness, Status::Online);
    let back = harness.intent(Intent::ToggleDeafen);
    assert_eq!(cues(&back), [CueKind::Undeafened]);
    let back = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(cues(&back), [CueKind::Joined]);
}

/// F291: the mention sound goes through the same rule.
#[test]
fn the_mention_cue_is_silent_in_do_not_disturb() {
    let mut harness = connected();
    let mentioning = |id| {
        // Another room than the displayed one: the one in view is silent (F344).
        let mut message = super::message(id, super::DISCUSSION, BOB);
        message.mentions = MentionSet::Everyone;
        ServerMessage::MessageCreated { message }
    };
    choose(&mut harness, Status::DoNotDisturb);
    assert!(cues(&harness.message(ONE, mentioning(50))).is_empty());
    choose(&mut harness, Status::Invisible);
    assert_eq!(
        cues(&harness.message(ONE, mentioning(51))),
        [CueKind::Mention]
    );
}

/// My row in the members of the displayed server.
fn my_row(harness: &Harness) -> Option<Status> {
    let view = harness.server_view();
    let mine = view
        .members
        .members
        .iter()
        .find(|member| member.user == user(ME));
    mine.map(|member| member.status)
}

/// F284, S1: the chosen status is the status of the moment, the same on
/// every server: my row says it on the first one and on the second.
#[test]
fn the_chosen_status_holds_for_every_server() {
    let mut harness = connected();
    harness.connect_in_background(2, "Deux", Role::Member);
    for status in [Status::DoNotDisturb, Status::Invisible, Status::Away] {
        choose(&mut harness, status);
        assert_eq!(status_now(&harness), status);
        for server in [ONE, TWO] {
            harness.intent(Intent::SelectServer(server));
            assert_eq!(my_row(&harness), Some(status), "{server:?}");
        }
    }
}

/// F287, S11: during an automatic absence, a reconnection and a server
/// being added keep reading the system, so that their `auth` carries
/// "Away"; all servers stopped, the readings stop and are forgotten.
#[test]
fn the_automatic_absence_survives_a_reconnection() {
    let mut harness = connected();
    read(&mut harness, idle(15));
    assert_eq!(status_now(&harness), Status::Away);
    harness.event(ONE, ServerEventKind::Status(reconnecting()));
    assert!(wants_idle(&mut harness));
    assert_eq!(status_now(&harness), Status::Away);
    harness.connect_in_background(2, "Deux", Role::Member);
    assert_eq!(status_now(&harness), Status::Away);
    for server in [ONE, TWO] {
        let stopped = ConnectionStatus::Stopped(StopReason::Removed);
        harness.event(server, ServerEventKind::Status(stopped));
    }
    assert!(!wants_idle(&mut harness));
    assert_eq!(status_now(&harness), Status::Online);
}

/// F287: an Invisible member reconnects Invisible, whatever the system
/// says.
#[test]
fn an_invisible_member_reconnects_invisible() {
    let mut harness = connected();
    choose(&mut harness, Status::Invisible);
    read(&mut harness, idle(60));
    harness.event(ONE, ServerEventKind::Status(reconnecting()));
    assert_eq!(status_now(&harness), Status::Invisible);
}

/// F288, F290: the activity cancels the automatic "Away" only; a status
/// chosen by hand is never changed, neither by the idle time nor by the
/// activity: the readings stop, and the rule keeps it whatever they say.
#[test]
fn the_activity_cancels_only_the_automatic_absence() {
    let mut harness = connected();
    read(&mut harness, idle(20));
    assert_eq!(status_now(&harness), Status::Away);
    read(&mut harness, idle(0));
    assert_eq!(status_now(&harness), Status::Online);
    read(&mut harness, idle(20));
    let settings = AwaySettings {
        auto_away: AutoAway::On,
        delay: harness.model.interface.away_delay,
    };
    for status in [Status::Away, Status::DoNotDisturb, Status::Invisible] {
        choose(&mut harness, status);
        assert!(!wants_idle(&mut harness), "{status:?}");
        assert_eq!(status_now(&harness), status);
        for reading in [idle(0), idle(60)] {
            let now = effective(status, reading, VoicePresence::OutOfVoice, settings);
            assert_eq!(now, status, "{status:?}");
        }
    }
    // Back "Online" by hand: the 20 minutes read before the choice were
    // forgotten when the readings stopped; no old reading decides.
    choose(&mut harness, Status::Online);
    assert_eq!(status_now(&harness), Status::Online);
    read(&mut harness, idle(60));
    assert_eq!(status_now(&harness), Status::Away);
}

/// F290, S7: in voice, never "Away", locked screen included.
#[test]
fn nobody_goes_away_in_voice() {
    let mut harness = connected();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let locked = IdleReading::Available {
        idle: Duration::from_secs(3_600),
        session: SessionState::Locked,
    };
    read(&mut harness, locked);
    assert_eq!(status_now(&harness), Status::Online);
    harness.intent(Intent::LeaveVoice);
    read(&mut harness, locked);
    assert_eq!(status_now(&harness), Status::Away);
}

/// F287: the client starts "Online"; the chosen status is never written
/// in the interface settings, so a relaunch starts "Online" again.
#[test]
fn a_relaunch_starts_online() {
    let mut harness = connected();
    assert_eq!(status_now(&harness), Status::Online);
    choose(&mut harness, Status::DoNotDisturb);
    let dir = tempfile::tempdir().unwrap();
    harness.model.interface.save(dir.path()).unwrap();
    let saved = std::fs::read_to_string(dir.path().join("interface.json")).unwrap();
    for word in ["do_not_disturb", "status"] {
        assert!(!saved.contains(word), "{saved}");
    }
    let relaunched = Harness::new();
    assert_eq!(relaunched.model.presence.chosen, Status::Online);
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap(),
        harness.model.interface
    );
}

/// The system is read only when the rule can change something: a source,
/// "Online" chosen, the setting checked, out of voice, a server that is
/// not stopped.
#[test]
fn the_readings_stop_when_the_rule_cannot_change_anything() {
    let mut harness = Harness::new();
    harness.model.set_idle_supported(true);
    assert!(!wants_idle(&mut harness), "no server");
    harness.connect(1, "Un", Role::Member);
    assert!(wants_idle(&mut harness));
    for status in [Status::Away, Status::DoNotDisturb, Status::Invisible] {
        choose(&mut harness, status);
        assert!(!wants_idle(&mut harness), "{status:?}");
    }
    choose(&mut harness, Status::Online);
    harness.model.interface.auto_away = AutoAway::Off;
    assert!(!wants_idle(&mut harness));
    harness.model.interface.auto_away = AutoAway::On;
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert!(!wants_idle(&mut harness));
    harness.intent(Intent::LeaveVoice);
    assert!(wants_idle(&mut harness));
    harness.model.set_idle_supported(false);
    assert!(!wants_idle(&mut harness), "F292");
}

/// F284: the menu of my avatar opens, shows the four statuses with the
/// chosen one marked, and a click chooses one and closes it; Escape closes
/// it without anything else.
#[test]
fn the_status_menu_chooses_in_two_clicks() {
    let mut harness = connected();
    assert_eq!(harness.server_view().status_menu.choices, None);
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    let choices = harness.server_view().status_menu.choices.unwrap();
    let shown: Vec<_> = choices
        .iter()
        .map(|choice| (choice.label.as_str(), choice.chosen))
        .collect();
    assert_eq!(
        shown,
        [
            ("En ligne", true),
            ("Absent", false),
            ("Ne pas déranger", false),
            ("Invisible", false)
        ]
    );
    choose(&mut harness, Status::DoNotDisturb);
    assert_eq!(harness.server_view().status_menu.choices, None);
    assert_eq!(harness.model.presence.chosen, Status::DoNotDisturb);
    assert_eq!(harness.view().my_status, Status::DoNotDisturb, "top bar");
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(harness.server_view().status_menu.choices, None);
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    assert_eq!(harness.server_view().status_menu.choices, None);
}

/// Status of a member in the list (F285, F286): the one the server gives,
/// followed by `status_changed`; mine is my status of the moment,
/// "Invisible" included; someone who leaves the list leaves it.
#[test]
fn the_member_list_follows_the_statuses() {
    let mut harness = connected();
    let status_of = |harness: &Harness, who: u64| {
        let view = harness.server_view();
        let found = view
            .members
            .members
            .iter()
            .find(|member| member.user == user(who));
        found.map(|member| member.status)
    };
    assert_eq!(status_of(&harness, BOB), Some(Status::Online));
    let changed = ProfileEvent::StatusChanged {
        user_id: user(BOB),
        status: Status::DoNotDisturb,
    };
    harness.message(ONE, ServerMessage::Profile(changed));
    assert_eq!(status_of(&harness, BOB), Some(Status::DoNotDisturb));
    choose(&mut harness, Status::Invisible);
    assert_eq!(status_of(&harness, ME), Some(Status::Invisible));
    choose(&mut harness, Status::Online);
    read(&mut harness, idle(15));
    assert_eq!(status_of(&harness, ME), Some(Status::Away));
    harness.message(ONE, ServerMessage::UserDisconnected { user_id: user(BOB) });
    assert_eq!(status_of(&harness, BOB), None);
    let carol = OnlineUser {
        user_id: user(3),
        nickname: disvoice_protocol::Nickname::new("carol").unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: Status::Away,
        avatar: None,
    };
    harness.message(ONE, ServerMessage::UserConnected { user: carol });
    assert_eq!(status_of(&harness, 3), Some(Status::Away));
    // A `status_changed` for someone I do not see adds nobody.
    let unknown = ProfileEvent::StatusChanged {
        user_id: user(9),
        status: Status::Online,
    };
    harness.message(ONE, ServerMessage::Profile(unknown));
    assert_eq!(status_of(&harness, 9), None);
}
