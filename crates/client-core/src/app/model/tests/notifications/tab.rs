//! The click on a notification (F346), the "Notifications" tab (F348,
//! F349) and the system's "Do not disturb" mode (F344).

use disvoice_protocol::MentionSet;

use super::super::{DISCUSSION, Harness, channel};
use super::{ADDRESS, SERVER, behind, cues, naming_me, said, saved, shown, shown_tab, tab};
use crate::app::command::{Command, NotifyCommand};
use crate::app::intent::{DesktopIntent, Intent, NotifyIntent, SettingsTab};
use crate::audio::CueKind;
use crate::desktop::{Authorization, QuietMode};
use crate::notify::{Switch, Target};

/// F346: a click opens the server on the place; on a place gone, the
/// server alone; a foreign key opens nothing.
#[test]
fn a_click_opens_the_place_or_its_server() {
    let mut harness = behind();
    harness.intent(Intent::OpenHome);
    let key = Target {
        address: ADDRESS.to_owned(),
        place: channel(DISCUSSION),
    }
    .key();
    harness.intent(Intent::Notify(NotifyIntent::Clicked(key)));
    assert_eq!(harness.model.current(), Some((SERVER, channel(DISCUSSION))));
    harness.intent(Intent::OpenHome);
    let gone = Target {
        address: ADDRESS.to_owned(),
        place: channel(999),
    }
    .key();
    harness.intent(Intent::Notify(NotifyIntent::Clicked(gone)));
    assert_eq!(harness.model.selected(), Some(SERVER));
    assert_ne!(harness.model.current(), Some((SERVER, channel(999))));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::Notify(NotifyIntent::Clicked("x".into())));
    assert_eq!(harness.model.selected(), None);
}

/// F348, F349: the tab reads the authorization again; refused, its text
/// and the button to the system's settings; unavailable, its text alone.
#[test]
fn the_tab_shows_the_authorization() {
    let mut harness = behind();
    harness.intent(Intent::OpenSettings);
    let opened = harness.intent(Intent::ShowSettingsTab(SettingsTab::Notifications));
    assert!(matches!(
        opened.as_slice(),
        [Command::Notify(NotifyCommand::Authorize)]
    ));
    let tab = shown_tab(&harness);
    assert_eq!(tab.system.note, None, "not read yet");
    assert!(tab.system.enabled);
    assert!(tab.system.on && tab.everyone.on && tab.replies.on && !tab.hide_preview.on);
    let selected: Vec<bool> = tab
        .default_levels
        .iter()
        .map(|level| level.selected)
        .collect();
    assert_eq!(selected, [false, true, false], "Mentions only by default");
    harness.intent(Intent::Notify(NotifyIntent::Authorization(
        Authorization::Denied,
    )));
    let tab = shown_tab(&harness);
    assert_eq!(
        tab.system.note.as_deref(),
        Some("Les notifications sont bloquées par le système.")
    );
    let (label, open) = tab.open_settings.expect("button");
    assert_eq!(label, "Ouvrir les réglages du système");
    assert!(matches!(
        harness.intent(open).as_slice(),
        [Command::Notify(NotifyCommand::OpenSettings)]
    ));
    harness.intent(Intent::Notify(NotifyIntent::Authorization(
        Authorization::Unavailable,
    )));
    let tab = shown_tab(&harness);
    assert_eq!(
        tab.system.note.as_deref(),
        Some("Indisponible sur ce système.")
    );
    assert!(!tab.system.enabled, "greyed (F129)");
    assert!(tab.open_settings.is_none());
}

/// F349, F344: "Notify me for @all" unticked: `@tous` shows no more,
/// and keeps its "Mention" sound (F115); "System notifications"
/// unticked: no notification, the sound stays.
#[test]
fn the_boxes_of_the_tab_apply() {
    let mut harness = behind();
    let everyone = harness.message(SERVER, said(40, DISCUSSION, "@tous", MentionSet::Everyone));
    assert_eq!(shown(&everyone).len(), 1);
    let tab = tab(&mut harness);
    harness.intent(tab.everyone.intent);
    let everyone = harness.message(SERVER, said(41, DISCUSSION, "@tous", MentionSet::Everyone));
    assert!(shown(&everyone).is_empty());
    assert_eq!(cues(&everyone), [CueKind::Mention]);
    harness.intent(tab.system.intent);
    harness.intent(Intent::Cancel);
    let named = harness.message(SERVER, said(42, DISCUSSION, "@alice", naming_me()));
    assert!(shown(&named).is_empty());
    assert_eq!(cues(&named), [CueKind::Mention]);
}

/// F346: a click on a notification of a server no longer listed opens
/// nothing, and nothing breaks.
#[test]
fn a_click_towards_a_removed_server_does_nothing() {
    let mut harness = behind();
    harness.intent(Intent::RemoveServer(SERVER));
    harness.intent(Intent::ConfirmRemoveServer);
    let key = Target {
        address: ADDRESS.to_owned(),
        place: channel(DISCUSSION),
    }
    .key();
    let commands = harness.intent(Intent::Notify(NotifyIntent::Clicked(key)));
    assert!(commands.is_empty());
    assert_eq!(harness.model.selected(), None);
}

/// M3: a click with the settings page open closes it, so the place is in
/// sight.
#[test]
fn a_click_closes_the_settings_page() {
    let mut harness = behind();
    tab(&mut harness);
    let key = Target {
        address: ADDRESS.to_owned(),
        place: channel(DISCUSSION),
    }
    .key();
    harness.intent(Intent::Notify(NotifyIntent::Clicked(key)));
    assert!(harness.view().modal.is_none());
    assert_eq!(harness.model.current(), Some((SERVER, channel(DISCUSSION))));
}

/// I2, F344: the settings page over the displayed place hides it: a
/// mention there notifies and rings, and stays unread.
#[test]
fn the_settings_page_hides_the_place() {
    let mut harness = behind();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(true)));
    tab(&mut harness);
    let before = unread_here(&harness);
    let commands = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert_eq!(shown(&commands).len(), 1);
    assert_eq!(cues(&commands), [CueKind::Mention]);
    assert_eq!(unread_here(&harness), before + 1, "not read unseen");
}

fn unread_here(harness: &Harness) -> u64 {
    let state = harness.states.servers.get(&SERVER).expect("server");
    state.unread(channel(DISCUSSION))
}

/// M6, F348: back in front with the tab shown, the authorization is read
/// again; with another tab, not.
#[test]
fn the_tab_reads_the_authorization_again_in_front() {
    let mut harness = behind();
    tab(&mut harness);
    let commands = harness.intent(Intent::Desktop(DesktopIntent::Foreground(true)));
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::Notify(NotifyCommand::Authorize)))
    );
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
    let commands = harness.intent(Intent::Desktop(DesktopIntent::Foreground(true)));
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::Notify(NotifyCommand::Authorize)))
    );
}

/// F349: where the system's "Do not disturb" mode cannot be read, its box
/// is greyed with « Indisponible sur ce système. »; readable, it is
/// enabled, ticked by default, and a click keeps it.
#[test]
fn the_quiet_box_is_greyed_where_the_mode_is_unreadable() {
    let mut harness = behind();
    let greyed = tab(&mut harness).quiet_sounds;
    assert_eq!(
        greyed.label,
        "Couper les sons de messages quand le système est en « Ne pas déranger »"
    );
    assert!(greyed.on && !greyed.enabled);
    assert_eq!(greyed.note.as_deref(), Some("Indisponible sur ce système."));
    harness.model.set_quiet_available(true);
    let shown = shown_tab(&harness).quiet_sounds;
    assert!(shown.on && shown.enabled);
    assert_eq!(shown.note, None);
    let kept = saved(&harness.intent(shown.intent)).expect("kept");
    assert_eq!(kept.quiet_sounds, Switch::Off);
    assert!(!shown_tab(&harness).quiet_sounds.on);
}

/// F344, F358: the system in "Do not disturb", the box ticked: the
/// message plays no sound, its notification still goes to the system;
/// the other sounds play. The box unticked, the message sound plays.
#[test]
fn the_system_quiet_mode_mutes_the_message_sounds() {
    let mut harness = behind();
    harness.model.set_quiet_available(true);
    assert!(harness.model.wants_quiet());
    harness.model.quiet_read(QuietMode::Active);
    let named = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert_eq!(shown(&named).len(), 1, "left to the system");
    assert!(cues(&named).is_empty());
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicMuted]
    );
    harness.intent(Intent::Notify(NotifyIntent::ToggleQuietSounds));
    assert!(!harness.model.wants_quiet(), "no reading needed");
    harness.model.quiet_read(QuietMode::Active);
    let named = harness.message(SERVER, said(41, DISCUSSION, "@alice", naming_me()));
    assert_eq!(cues(&named), [CueKind::Mention]);
}

/// F349: where the mode cannot be read, a reading changes nothing.
#[test]
fn an_unreadable_mode_never_mutes() {
    let mut harness = behind();
    assert!(!harness.model.wants_quiet());
    harness.model.quiet_read(QuietMode::Active);
    let named = harness.message(SERVER, said(40, DISCUSSION, "@alice", naming_me()));
    assert_eq!(cues(&named), [CueKind::Mention]);
}
