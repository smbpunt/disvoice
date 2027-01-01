//! Each icon is in the binary, and each button has its own.

use super::*;

const ACTIONS: [MessageAction; 7] = [
    MessageAction::React,
    MessageAction::Reply,
    MessageAction::Edit,
    MessageAction::Pin,
    MessageAction::Unpin,
    MessageAction::CopyText,
    MessageAction::Delete,
];

const ALL: [VoiceIcon; 5] = [
    VoiceIcon::Mic,
    VoiceIcon::MicOff,
    VoiceIcon::Headphones,
    VoiceIcon::HeadphoneOff,
    VoiceIcon::Megaphone,
];

/// Each icon loads through the source, from the binary (`Borrowed`:
/// the embedded bytes, without reading a file), and is an SVG.
#[test]
fn every_embedded_icon_loads_from_the_binary() {
    let library = [
        STAR,
        STAR_FILLED,
        CHEVRON_DOWN,
        CHEVRON_RIGHT,
        ELLIPSIS,
        FOLDER_PLUS,
        MESSAGE_SQUARE,
        PHONE,
        SETTINGS,
        SMILE,
        PIN,
        SEARCH,
        WINDOW_MINIMIZE,
        WINDOW_MAXIMIZE,
        WINDOW_RESTORE,
        WINDOW_CLOSE,
    ];
    let icons: Vec<&str> = ALL
        .map(path)
        .into_iter()
        .chain([CHEVRON_LEFT, HOUSE])
        .chain(library)
        .chain(FormatButton::ALL.map(format))
        .chain([REPLY, PENCIL, PIN_OFF, TRASH, CHECK, KICK, BAN])
        .chain([FULLSCREEN, EXIT_FULLSCREEN, OPEN_WINDOW])
        .chain([VOLUME, VOLUME_OFF, ENLARGE, GRID])
        .chain([
            SEE_AS, GIVE_BACK, LAYERS, GRIP, PLUS, REVEAL, BELL_OFF, VIDEO, VIDEO_OFF,
        ])
        .collect();
    for path in &icons {
        let text = loaded_svg(path);
        assert!(text.contains("viewBox=\"0 0 24 24\""), "{path}");
    }
    let logo = [LOGO_BARS, LOGO_DOT];
    for path in logo {
        assert!(loaded_svg(path).contains("viewBox=\"0 0 30 30\""), "{path}");
    }
    // Each embedded file is verified above, and listed.
    assert_eq!(icons.len() + logo.len(), EMBEDDED.len());
    let icons_listed = Assets.list("icons/").expect("list").len();
    let logo_listed = Assets.list("logo/").expect("list").len();
    assert_eq!(icons_listed + logo_listed, EMBEDDED.len());
}

/// File loaded by the source, from the binary (`Borrowed`), and
/// which is an SVG.
fn loaded_svg(path: &str) -> String {
    let loaded = Assets.load(path).expect("loading").expect(path);
    assert!(matches!(loaded, Cow::Borrowed(_)), "{path} read elsewhere");
    let text = std::str::from_utf8(&loaded).expect("text");
    assert!(text.trim_start().starts_with("<svg"), "{path}");
    text.to_owned()
}

#[test]
fn an_unknown_path_is_not_found() {
    assert!(Assets.load("icons/inconnue.svg").expect("source").is_none());
    assert!(Assets.load("").expect("source").is_none());
}

#[test]
fn each_voice_icon_has_its_own_file() {
    let mut paths = ALL.map(path).to_vec();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), ALL.len());
}

/// F462, F463: each button of a video has its own icon.
#[test]
fn each_video_button_has_its_own_icon() {
    let buttons = [
        VideoButton::Mute,
        VideoButton::Unmute,
        VideoButton::Enlarge,
        VideoButton::Grid,
        VideoButton::Fullscreen,
        VideoButton::ExitFullscreen,
        VideoButton::OpenWindow,
        VideoButton::Stop,
        VideoButton::Hide,
    ];
    let mut paths = buttons.map(video_button).to_vec();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), buttons.len());
}

/// F226: each action of a message has its own icon.
#[test]
fn each_message_action_has_its_own_icon() {
    let mut paths = ACTIONS.map(message_action).to_vec();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), ACTIONS.len());
}

/// F195: each button of the bar has its own icon.
#[test]
fn each_format_button_has_its_own_icon() {
    let mut paths = FormatButton::ALL.map(format).to_vec();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), FormatButton::ALL.len());
}
