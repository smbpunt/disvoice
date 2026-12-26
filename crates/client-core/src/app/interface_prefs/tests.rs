use disvoice_protocol::WebcamDefinition;

use super::*;
use crate::app::video_prefs::ShareSound;
use crate::media::{Definition, Smoothness};

/// F273: a file from before the setting, or with an unknown value,
/// plays the GIFs; unticked, it is kept from one launch to the next.
#[test]
fn gifs_play_automatically_unless_saved_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"dark"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.gif_autoplay, GifAutoplay::On);
    let off = InterfacePrefs {
        gif_autoplay: GifAutoplay::On.toggled(),
        ..read
    };
    off.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""gif_autoplay": "off""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), off);
    std::fs::write(&path, r#"{"gif_autoplay":"parfois"}"#).unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap().gif_autoplay,
        GifAutoplay::On
    );
}

/// F493: the five themes of Disvoice are kept by their name.
#[test]
fn the_five_themes_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    for (theme, name) in [
        (ThemeChoice::System, "system"),
        (ThemeChoice::Light, "light"),
        (ThemeChoice::Dark, "dark"),
        (ThemeChoice::Neon, "neon"),
        (ThemeChoice::BlackAndRed, "black_and_red"),
        (ThemeChoice::LightLines, "light_lines"),
    ] {
        std::fs::write(&path, format!(r#"{{"theme":"{name}"}}"#)).unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.theme, theme);
        read.save(dir.path()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!(r#""theme": "{name}""#)), "{text}");
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), read);
    }
}

/// F493: an unknown or unreadable theme is "System", and the rest of the
/// file is kept; a file that says nothing is "System" too.
#[test]
fn an_unknown_theme_is_the_system_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    for theme in [r#""violet""#, r#""Neon""#, r#""""#, "3", "null", "[]", "{}"] {
        std::fs::write(&path, format!(r#"{{"theme":{theme},"language":"en"}}"#)).unwrap();
        let read = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(read.theme, ThemeChoice::System, "{theme}");
        assert_eq!(read.language, LanguageChoice::En, "{theme}");
    }
    let damaged: [&[u8]; 4] = [b"", b"[]", br#"{"theme":"neon""#, b"\xff\xfe"];
    for file in damaged {
        std::fs::write(&path, file).unwrap();
        let read = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(read.theme, ThemeChoice::System, "{file:?}");
    }
}

/// F498: a file from before the setting, or with an unreadable value, lets
/// the backdrop move and keeps the rest; ticked, it is kept from one launch to
/// the next.
#[test]
fn the_backdrop_moves_unless_saved_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"neon"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.fixed_backdrop, FixedBackdrop::Off);
    let fixed = InterfacePrefs {
        fixed_backdrop: FixedBackdrop::Off.toggled(),
        ..read
    };
    fixed.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""fixed_backdrop": "on""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), fixed);
    for value in [r#""parfois""#, "true", "1", "null", "[]", "{}"] {
        let file = format!(r#"{{"theme":"neon","fixed_backdrop":{value}}}"#);
        std::fs::write(&path, file).unwrap();
        let read = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(read.fixed_backdrop, FixedBackdrop::Off, "{value}");
        assert_eq!(read.theme, ThemeChoice::Neon, "{value}");
    }
}

/// F510: a file from before the setting, or with an unreadable value, follows
/// the themes of the servers and keeps the rest; ticked, it is kept from one
/// launch to the next.
#[test]
fn the_themes_of_the_servers_are_followed_unless_saved_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"neon"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.server_themes, ServerThemes::Followed);
    let ignored = InterfacePrefs {
        server_themes: ServerThemes::Followed.toggled(),
        ..read
    };
    ignored.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""server_themes": "ignored""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), ignored);
    for value in [r#""parfois""#, "true", "null", "{}"] {
        let file = format!(r#"{{"theme":"neon","server_themes":{value}}}"#);
        std::fs::write(&path, file).unwrap();
        let read = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(read.server_themes, ServerThemes::Followed, "{value}");
        assert_eq!(read.theme, ThemeChoice::Neon, "{value}");
    }
}

/// F531: a file that says nothing, or with an unreadable value, is no
/// agreement to contact YouTube; given, it is kept from one launch to the
/// next.
#[test]
fn youtube_is_never_agreed_to_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"neon"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.youtube, YoutubeAgreement::NotGiven);
    let given = InterfacePrefs {
        youtube: YoutubeAgreement::Given,
        ..read
    };
    given.save(dir.path()).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.youtube, YoutubeAgreement::Given);
    for value in [r#""yes""#, "true", "null", "{}"] {
        let file = format!(r#"{{"theme":"neon","youtube":{value}}}"#);
        std::fs::write(&path, file).unwrap();
        let read = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(read.youtube, YoutubeAgreement::NotGiven, "{value}");
        assert_eq!(read.theme, ThemeChoice::Neon, "{value}");
    }
}

/// F161, F186: the choices are kept from one launch to the next.
#[test]
fn choices_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap(),
        InterfacePrefs::default(),
        "first launch: \"System\" everywhere"
    );
    let chosen = InterfacePrefs {
        theme: ThemeChoice::Light,
        fixed_backdrop: FixedBackdrop::On,
        server_themes: ServerThemes::Ignored,
        language: LanguageChoice::En,
        last_visit: Some(Timestamp(1_796_161_200_000)),
        download_dir: Some(dir.path().join("downloads")),
        gif_autoplay: GifAutoplay::Off,
        profile_photos: ProfilePhotos::Hidden,
        link_previews: LinkPreviews::Hidden,
        auto_away: AutoAway::Off,
        away_delay: AwayDelay::Minutes30,
        close_to_tray: CloseToTray::Off,
        start_minimized: StartMinimized::On,
        video: VideoPrefs {
            definition: Definition::Source,
            smoothness: Smoothness::Fluid,
            sound: ShareSound::Off,
            webcam: WebcamDefinition::MAX,
        },
        storage_alerts: AlertClosings::new(),
        youtube: YoutubeAgreement::Given,
    };
    chosen.save(dir.path()).unwrap();
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), chosen);
}

/// F267: a closed storage alert banner is kept by server from one
/// launch to the next; unreadable, no banner is closed and the other
/// settings stay.
#[test]
fn closed_alert_banners_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = InterfacePrefs::default();
    crate::app::storage_alert::close(
        &mut prefs.storage_alerts,
        "alpha.example:7000".into(),
        disvoice_protocol::AlertPercent::new(75).unwrap(),
        Timestamp(1_796_161_200_000),
    );
    prefs.save(dir.path()).unwrap();
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), prefs);
    std::fs::write(
        dir.path().join(INTERFACE_FILE),
        r#"{"theme":"dark","storage_alerts":{"alpha.example:7000":{"at":1,"threshold":0}}}"#,
    )
    .unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert!(read.storage_alerts.is_empty());
    assert_eq!(read.theme, ThemeChoice::Dark);
}

/// F288: both away settings are kept from one launch to the next; an
/// unreadable value gives back its default (checked, 15 minutes) without
/// losing the other settings.
#[test]
fn away_settings_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    let first = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(first.auto_away, AutoAway::On);
    assert_eq!(first.away_delay, AwayDelay::Minutes15);
    for delay in AwayDelay::ALL {
        let saved = InterfacePrefs {
            auto_away: AutoAway::Off,
            away_delay: delay,
            ..InterfacePrefs::default()
        };
        saved.save(dir.path()).unwrap();
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), saved);
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""auto_away": "off""#), "{text}");
    assert!(text.contains(r#""away_delay": 60"#), "{text}");
    std::fs::write(
        &path,
        r#"{"theme":"dark","auto_away":"parfois","away_delay":7}"#,
    )
    .unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.auto_away, AutoAway::On);
    assert_eq!(read.away_delay, AwayDelay::Minutes15);
    assert_eq!(read.theme, ThemeChoice::Dark);
    std::fs::write(&path, r#"{"auto_away":"off","away_delay":"5"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.auto_away, AutoAway::Off);
    assert_eq!(read.away_delay, AwayDelay::Minutes15);
    std::fs::write(&path, "{ pas du json").unwrap();
    let fallback = InterfacePrefs::load_or_default(dir.path());
    assert_eq!(fallback.auto_away, AutoAway::On);
    assert_eq!(fallback.away_delay, AwayDelay::Minutes15);
}

/// An unknown value loses only that setting; a damaged
/// file is reported, and the caller starts again from the default values.
#[test]
fn a_damaged_file_is_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(
        &path,
        r#"{"theme":"violet","language":"en","last_visit":"hier","extra":1}"#,
    )
    .unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.theme, ThemeChoice::System);
    assert_eq!(read.language, LanguageChoice::En);
    assert_eq!(read.last_visit, None);
    std::fs::write(&path, "{ pas du json").unwrap();
    assert!(InterfacePrefs::load(dir.path()).is_err());
    assert_eq!(
        InterfacePrefs::load_or_default(dir.path()),
        InterfacePrefs::default()
    );
    std::fs::write(&path, r#"{"language":42}"#).unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap(),
        InterfacePrefs::default()
    );
}

/// F301: a file from before the setting, or with an unknown value, shows
/// the pictures; hidden, it is kept from one launch to the next.
#[test]
fn profile_photos_are_shown_unless_saved_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"dark"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.profile_photos, ProfilePhotos::Shown);
    let hidden = InterfacePrefs {
        profile_photos: ProfilePhotos::Shown.toggled(),
        ..read
    };
    hidden.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""profile_photos": "hidden""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), hidden);
    std::fs::write(&path, r#"{"profile_photos":"parfois"}"#).unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap().profile_photos,
        ProfilePhotos::Shown
    );
}

/// F396: a file from before the setting, or with an unknown value, shows
/// the previews; hidden, it is kept from one launch to the next.
#[test]
fn link_previews_are_shown_unless_saved_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"dark"}"#).unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.link_previews, LinkPreviews::Shown);
    let hidden = InterfacePrefs {
        link_previews: LinkPreviews::Shown.toggled(),
        ..read
    };
    hidden.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""link_previews": "hidden""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), hidden);
    std::fs::write(&path, r#"{"link_previews":"parfois"}"#).unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap().link_previews,
        LinkPreviews::Shown
    );
}

/// F350, F355: the close button hides and the client does not start
/// minimized until changed; both choices are kept in `interface.json`.
#[test]
fn the_window_settings_have_their_defaults_and_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.close_to_tray, CloseToTray::On);
    assert_eq!(read.start_minimized, StartMinimized::Off);
    let changed = InterfacePrefs {
        close_to_tray: CloseToTray::On.toggled(),
        start_minimized: StartMinimized::Off.toggled(),
        ..read
    };
    changed.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(dir.path().join(INTERFACE_FILE)).unwrap();
    assert!(text.contains(r#""close_to_tray": "off""#), "{text}");
    assert!(text.contains(r#""start_minimized": "on""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), changed);
}

/// F454: the settings of the launcher of a file from before it, or unreadable,
/// are the default ones, each apart; nothing says which source was chosen
/// (F451, F453).
#[test]
fn unreadable_launcher_settings_give_the_default_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    let read = |text: &str| {
        std::fs::write(&path, text).unwrap();
        InterfacePrefs::load(dir.path()).unwrap().video
    };
    let default = read(r#"{"theme":"dark"}"#);
    assert_eq!(default.definition, Definition::FullHd);
    assert_eq!(default.smoothness, Smoothness::Standard);
    assert_eq!(default.sound, ShareSound::On);
    assert_eq!(default.webcam, WebcamDefinition::DEFAULT);
    let half = r#"{"video":{"definition":"8k","sound":"off","webcam":"1440p"}}"#;
    let sound = ShareSound::Off;
    assert_eq!(read(half), VideoPrefs { sound, ..default });
    assert_eq!(read(r#"{"video":3}"#), default);

    InterfacePrefs::default().save(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<_> = saved["video"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["definition", "smoothness", "sound", "webcam"]);
}

/// F503, F504: an imported theme is kept by its identifier, whether it is at
/// hand or not; one that is not an identifier gives "System" and costs nothing
/// else.
#[test]
fn an_imported_theme_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    let id = "0123456789abcdef0123456789abcdef";
    let write = |id: &str| {
        let text = format!(r#"{{"theme":{{"imported":"{id}"}},"fixed_backdrop":"on"}}"#);
        std::fs::write(&path, text).unwrap();
        InterfacePrefs::load(dir.path()).unwrap()
    };
    let read = write(id);
    let ThemeChoice::Imported(kept) = read.theme else {
        panic!("imported theme expected, got {:?}", read.theme);
    };
    assert_eq!(String::from(kept), id);
    read.save(dir.path()).unwrap();
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), read);
    let read = write("../../etc");
    assert_eq!(read.theme, ThemeChoice::System);
    assert_eq!(read.fixed_backdrop, FixedBackdrop::On);
}
