use super::*;

/// F216: a file from before V1.5, without the box, reads without an error
/// and the box is checked there; unchecked, it is kept.
#[test]
fn the_reply_notice_is_on_unless_saved_off() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(INTERFACE_FILE),
        r#"{"theme":"dark","language":"fr","last_visit":null}"#,
    )
    .unwrap();
    let read = InterfacePrefs::load(dir.path()).unwrap();
    assert_eq!(read.reply_notice, ReplyNotice::On);
    assert_eq!(read.theme, ThemeChoice::Dark);
    let off = InterfacePrefs {
        reply_notice: ReplyNotice::On.toggled(),
        ..read
    };
    off.save(dir.path()).unwrap();
    let text = std::fs::read_to_string(dir.path().join(INTERFACE_FILE)).unwrap();
    assert!(text.contains(r#""reply_notice": "off""#), "{text}");
    assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), off);
}

/// F273: a file from before the setting, or with an unknown value,
/// plays the GIFs; unticked, it is kept from one launch to the next.
#[test]
fn gifs_play_automatically_unless_saved_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(INTERFACE_FILE);
    std::fs::write(&path, r#"{"theme":"dark","reply_notice":"off"}"#).unwrap();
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

#[test]
fn the_theme_follows_the_choice_then_the_system() {
    use Appearance::{Dark, Light};
    assert_eq!(ThemeChoice::System.resolve(Light), Light);
    assert_eq!(ThemeChoice::System.resolve(Dark), Dark);
    assert_eq!(ThemeChoice::Light.resolve(Dark), Light);
    assert_eq!(ThemeChoice::Dark.resolve(Light), Dark);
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
        language: LanguageChoice::En,
        last_visit: Some(Timestamp(1_796_161_200_000)),
        reply_notice: ReplyNotice::Off,
        download_dir: Some(dir.path().join("downloads")),
        gif_autoplay: GifAutoplay::Off,
        profile_photos: ProfilePhotos::Hidden,
        auto_away: AutoAway::Off,
        away_delay: AwayDelay::Minutes30,
        close_to_tray: CloseToTray::Off,
        start_minimized: StartMinimized::On,
        storage_alerts: AlertClosings::new(),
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
    std::fs::write(&path, r#"{"reply_notice":"parfois"}"#).unwrap();
    assert_eq!(
        InterfacePrefs::load(dir.path()).unwrap().reply_notice,
        ReplyNotice::On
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
