use disvoice_theme::{BuiltIn, Rejected, Theme};

use super::{Appearance, NoTheme, ThemeChoice, Themes};

/// Each choice other than "System", with its theme.
const CHOSEN: [(ThemeChoice, BuiltIn); 5] = [
    (ThemeChoice::Light, BuiltIn::Light),
    (ThemeChoice::Dark, BuiltIn::Dark),
    (ThemeChoice::Neon, BuiltIn::Neon),
    (ThemeChoice::BlackAndRed, BuiltIn::BlackAndRed),
    (ThemeChoice::LightLines, BuiltIn::LightLines),
];

fn values(theme: BuiltIn) -> Theme {
    theme.theme().unwrap()
}

/// The five themes, `broken` refused.
fn without(broken: &[BuiltIn]) -> Result<Themes, NoTheme> {
    let refusal = || -> Rejected { Theme::parse(b"format = 1").unwrap_err() };
    Themes::readable(BuiltIn::ALL.map(|theme| {
        let read = if broken.contains(&theme) {
            Err(refusal())
        } else {
            theme.theme()
        };
        (theme, read)
    }))
}

/// F161, F162: "System" follows the system, and never takes another theme
/// than "Light" and "Dark".
#[test]
fn system_follows_the_system() {
    let themes = Themes::load().unwrap();
    let shown = |system| themes.shown(ThemeChoice::System, system);
    assert_eq!(*shown(Appearance::Light), values(BuiltIn::Light));
    assert_eq!(*shown(Appearance::Dark), values(BuiltIn::Dark));
    let [light, dark] = themes.of_system();
    assert_eq!(*light, values(BuiltIn::Light));
    assert_eq!(*dark, values(BuiltIn::Dark));
}

/// F493: a chosen theme applies whatever the system says.
#[test]
fn a_chosen_theme_ignores_the_system() {
    let themes = Themes::load().unwrap();
    for (choice, theme) in CHOSEN {
        for system in [Appearance::Light, Appearance::Dark] {
            assert_eq!(*themes.shown(choice, system), values(theme), "{choice:?}");
        }
    }
}

/// F493: one theme that cannot be read is replaced by that of the system, and
/// the others do not suffer from it.
#[test]
fn the_system_replaces_a_theme_that_cannot_be_read() {
    let themes = without(&[BuiltIn::Neon]).unwrap();
    let neon = |system| themes.shown(ThemeChoice::Neon, system);
    assert_eq!(*neon(Appearance::Light), values(BuiltIn::Light));
    assert_eq!(*neon(Appearance::Dark), values(BuiltIn::Dark));
    let other = themes.shown(ThemeChoice::LightLines, Appearance::Dark);
    assert_eq!(*other, values(BuiltIn::LightLines));
}

/// F493: there is a theme as long as one of them can be read, and a typed
/// error, not a panic, when none can.
#[test]
fn the_client_starts_with_the_themes_it_can_read() {
    let themes = without(&[BuiltIn::Dark]).unwrap();
    let shown = themes.shown(ThemeChoice::System, Appearance::Dark);
    assert_eq!(*shown, values(BuiltIn::Light));
    let themes = without(&[BuiltIn::Light, BuiltIn::Dark]).unwrap();
    let shown = themes.shown(ThemeChoice::Dark, Appearance::Light);
    assert_eq!(*shown, values(BuiltIn::Neon));
    assert_eq!(without(&BuiltIn::ALL).unwrap_err(), NoTheme);
}
