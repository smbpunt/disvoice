use super::*;

const OPEN: MenuVoice = MenuVoice {
    mic_muted: false,
    deafened: false,
    server_muted: false,
};

/// Labels of the menu, separators as "-".
fn labels(menu: &TrayMenu) -> Vec<String> {
    let mut labels = Vec::new();
    for (index, group) in menu.groups.iter().enumerate() {
        if index > 0 {
            labels.push("-".to_owned());
        }
        labels.extend(group.iter().map(|entry| entry.label.clone()));
    }
    labels
}

fn entry(menu: &TrayMenu, action: TrayAction) -> &TrayEntry {
    menu.entries()
        .find(|entry| entry.action == action)
        .expect("entry in the menu")
}

/// F350, A5: the close button hides only when checked and with an icon.
#[test]
fn the_close_button_hides_only_with_the_box_and_the_icon() {
    assert_eq!(close_action(CloseToTray::On, true), CloseAction::Hide);
    assert_eq!(close_action(CloseToTray::Off, true), CloseAction::Quit);
    assert_eq!(close_action(CloseToTray::On, false), CloseAction::Quit);
    assert_eq!(close_action(CloseToTray::Off, false), CloseAction::Quit);
}

/// F355: launched by the session with "Start minimized", the window is not
/// shown, unless the system has no icon to bring it back.
#[test]
fn a_minimized_launch_does_not_show_the_window() {
    assert!(!shows_at_launch(
        LaunchOrigin::Session,
        StartMinimized::On,
        true
    ));
    assert!(shows_at_launch(
        LaunchOrigin::Session,
        StartMinimized::On,
        false
    ));
    assert!(shows_at_launch(
        LaunchOrigin::Session,
        StartMinimized::Off,
        true
    ));
    assert!(shows_at_launch(
        LaunchOrigin::User,
        StartMinimized::On,
        true
    ));
    assert!(shows_at_launch(
        LaunchOrigin::User,
        StartMinimized::Off,
        true
    ));
}

/// F352: the menu of the specification, in French, everything open.
#[test]
fn the_menu_lists_the_entries_of_the_specification() {
    let menu = tray_menu(Lang::Fr, OPEN, Status::Online);
    assert_eq!(
        labels(&menu),
        [
            "Ouvrir Disvoice",
            "-",
            "Couper le micro",
            "Couper le son",
            "-",
            "En ligne",
            "Absent",
            "Ne pas déranger",
            "Invisible",
            "-",
            "Quitter",
        ]
    );
    assert!(menu.entries().all(|entry| entry.enabled));
    let checked: Vec<_> = menu
        .entries()
        .filter(|entry| entry.checked)
        .map(|entry| entry.action)
        .collect();
    assert_eq!(checked, [TrayAction::Status(Status::Online)]);
}

/// F352: the menu follows the language of the client.
#[test]
fn the_menu_follows_the_language() {
    let menu = tray_menu(Lang::En, OPEN, Status::DoNotDisturb);
    assert_eq!(
        labels(&menu),
        [
            "Open Disvoice",
            "-",
            "Mute microphone",
            "Mute sound",
            "-",
            "Online",
            "Away",
            "Do not disturb",
            "Invisible",
            "-",
            "Quit",
        ]
    );
    assert!(entry(&menu, TrayAction::Status(Status::DoNotDisturb)).checked);
    assert!(!entry(&menu, TrayAction::Status(Status::Online)).checked);
}

/// F352: each state of the microphone and the sound, in both languages;
/// "Mute microphone" cannot be chosen while an admin muted it.
#[test]
fn the_menu_words_each_voice_state() {
    let cases = [
        (
            OPEN,
            ("Couper le micro", "Couper le son"),
            ("Mute microphone", "Mute sound"),
        ),
        (
            MenuVoice {
                mic_muted: true,
                ..OPEN
            },
            ("Rétablir le micro", "Couper le son"),
            ("Unmute microphone", "Mute sound"),
        ),
        (
            MenuVoice {
                mic_muted: true,
                deafened: true,
                server_muted: false,
            },
            ("Rétablir le micro", "Rétablir le son"),
            ("Unmute microphone", "Unmute sound"),
        ),
    ];
    for (voice, fr, en) in cases {
        for (lang, (mic, sound)) in [(Lang::Fr, fr), (Lang::En, en)] {
            let menu = tray_menu(lang, voice, Status::Away);
            assert_eq!(entry(&menu, TrayAction::ToggleMic).label, mic);
            assert_eq!(entry(&menu, TrayAction::ToggleDeafen).label, sound);
            assert!(entry(&menu, TrayAction::ToggleMic).enabled);
        }
    }
    let admin = MenuVoice {
        mic_muted: true,
        deafened: false,
        server_muted: true,
    };
    for lang in [Lang::Fr, Lang::En] {
        let menu = tray_menu(lang, admin, Status::Online);
        assert!(!entry(&menu, TrayAction::ToggleMic).enabled);
        assert!(entry(&menu, TrayAction::ToggleDeafen).enabled);
    }
}

/// F352: each entry stands for the action of its button in the client;
/// "Open Disvoice" is left to the interface, which brings the window back.
#[test]
fn each_entry_sends_the_intent_of_its_button() {
    let menu = tray_menu(Lang::Fr, OPEN, Status::Online);
    let buttons: Vec<Option<Intent>> = menu
        .entries()
        .map(|entry| button_intent(entry.action))
        .collect();
    let status = |status| Some(Intent::Profile(ProfileIntent::ChooseStatus(status)));
    assert_eq!(
        buttons,
        [
            None,
            Some(Intent::ToggleMic),
            Some(Intent::ToggleDeafen),
            status(Status::Online),
            status(Status::Away),
            status(Status::DoNotDisturb),
            status(Status::Invisible),
            None,
        ]
    );
    assert_eq!(tray_intent(TrayAction::Open), None);
    assert_eq!(tray_intent(TrayAction::Quit), Some(Intent::Quit));
    assert_eq!(
        tray_intent(TrayAction::ToggleMic),
        Some(Intent::Desktop(DesktopIntent::Tray(TrayAction::ToggleMic)))
    );
}

/// F354: the badge counts personal mentions and replies, then shows a dot
/// for ordinary unreads, then nothing.
#[test]
fn the_badge_comes_from_the_unreads() {
    let activity = |personal, everyone, unread| Activity {
        personal,
        everyone,
        unread,
        direct: 0,
        direct_mentions: 0,
    };
    assert_eq!(badge(activity(2, 1, 9)), Badge::Count(2));
    assert_eq!(badge(activity(120, 0, 120)).label().as_deref(), Some("99+"));
    // `@all` alone is not personal: a dot.
    assert_eq!(badge(activity(0, 3, 3)), Badge::Dot);
    assert_eq!(badge(activity(0, 0, 1)), Badge::Dot);
    assert_eq!(badge(activity(0, 0, 0)), Badge::Nothing);
}
