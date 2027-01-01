//! F617: a nickname in the color of its role is read on every theme, in every
//! place it is drawn.

use super::super::pairs::{Pair, Role, pair};
use super::*;
use crate::built_in::BuiltIn;
use crate::color::Color;

const WHITE: Rgb = super::WHITE.1;
const BLACK: Rgb = super::BLACK.1;

fn named(colors: RoleColors<Rgb>) -> [(&'static str, Rgb); 9] {
    [
        ("white", colors.white),
        ("blue", colors.blue),
        ("green", colors.green),
        ("violet", colors.violet),
        ("pink", colors.pink),
        ("orange", colors.orange),
        ("turquoise", colors.turquoise),
        ("yellow", colors.yellow),
        ("gray", colors.gray),
    ]
}

/// A theme of the application as an imported one, some of its text replaced.
fn imported(from: BuiltIn, changes: &[(&str, &str)]) -> Theme {
    let mut file = from.source().to_owned();
    let name = from.theme().unwrap().name.to_string();
    let renamed = (format!("name = \"{name}\""), "name = \"Test\"".to_owned());
    let changes = changes.iter().map(|(a, b)| ((*a).into(), (*b).into()));
    for (from, to) in std::iter::once(renamed).chain(changes) {
        assert!(file.contains(&from), "{from}");
        file = file.replace(&from, &to);
    }
    Theme::parse(file.as_bytes()).unwrap()
}

/// What the client draws under a nickname, spelled out here and not read from
/// the code under test: the message list and the list of the members.
const PLACES: [&[Key]; 5] = [
    &[Key::Panel],
    &[Key::Panel, Key::Hover],
    &[Key::Panel, Key::Selected],
    &[Key::Panel, Key::Mentioned],
    &[Key::Panel, Key::Target],
];

/// What is under 4.5:1, judged by the code that warns about the themes.
fn hard_to_read(theme: &Theme, image: Option<ImageTones>) -> Vec<String> {
    let scenes = scene::scenes(theme, image);
    let mut failures = Vec::new();
    for (name, color) in named(theme.role_colors(image)) {
        for place in PLACES {
            let judged = Pair {
                ink: Color::opaque(color),
                ..pair(theme, Role::Text, Key::Text, place)
            };
            let ratio = scene::worst(&judged, &scenes);
            if ratio < TEXT_MINIMUM {
                let (theme, on) = (&theme.name, &judged.on);
                failures.push(format!("{theme}: {name} on {on}: {ratio:.2}"));
            }
        }
    }
    failures
}

/// Smallest distance between two of the nine, in steps of a component.
fn closest(theme: &Theme, image: Option<ImageTones>) -> (u32, String) {
    let colors = named(theme.role_colors(image));
    let mut closest = (u32::MAX, String::new());
    for (rank, (one, a)) in colors.iter().enumerate() {
        for (other, b) in &colors[rank + 1..] {
            let parts = a.components().into_iter().zip(b.components());
            let apart = parts.map(|(a, b)| u32::from(a.abs_diff(b))).sum();
            if apart < closest.0 {
                closest = (apart, format!("{}: {one} and {other}", theme.name));
            }
        }
    }
    closest
}

fn assert_readable_and_apart(theme: &Theme, image: Option<ImageTones>) {
    let failures = hard_to_read(theme, image);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let (apart, which) = closest(theme, image);
    println!(
        "{which}: {apart} {:06X?}",
        named(theme.role_colors(image)).map(|(_, c)| c.hex())
    );
    assert!(apart >= 30, "{which}: {apart}");
}

/// The five themes of the application: readable under the pointer and on a
/// message that names me too, and told apart.
#[test]
fn the_roles_are_readable_on_the_themes_of_the_application() {
    for built_in in BuiltIn::ALL {
        assert_readable_and_apart(&built_in.theme().unwrap(), None);
    }
}

/// Imported themes, whose layers under a message are not those of the
/// application: a bright mention, a bright hover, a colored panel.
#[test]
fn the_roles_are_readable_on_an_imported_theme() {
    let bright_rows = [
        ("hover = \"#FFFFFF 5%\"", "hover = \"#FFFFFF 22%\""),
        ("mentioned = \"#F2D54B 8%\"", "mentioned = \"#F2D54B 30%\""),
    ];
    let theme = imported(BuiltIn::Neon, &bright_rows);
    assert_ne!(
        theme.role_colors(None),
        BuiltIn::Neon.theme().unwrap().role_colors(None),
        "these rows ask for lighter colors"
    );
    assert_readable_and_apart(&theme, None);
    let colored = [("panel = \"#17181E 86%\"", "panel = \"#123A5C\"")];
    assert_readable_and_apart(&imported(BuiltIn::Neon, &colored), None);
    let paper = [("panel = \"#17181E 86%\"", "panel = \"#F4E8D0\"")];
    assert_readable_and_apart(&imported(BuiltIn::Neon, &paper), None);
}

/// The image of the background counts at its lightest and its darkest, under
/// its veil and the panel.
#[test]
fn the_roles_are_readable_over_a_background_image() {
    let image = [
        (
            "vignette = \"#000000 0%\"\n",
            "vignette = \"#000000 0%\"\nimage = { file = \"fond.png\", veil = \"#0E0F13 40%\" }\n",
        ),
        ("panel = \"#17181E 86%\"", "panel = \"#17181E 70%\""),
    ];
    let theme = imported(BuiltIn::Neon, &image);
    for (lightest, darkest) in [(WHITE, BLACK), (WHITE, WHITE), (BLACK, BLACK)] {
        let tones = Some(ImageTones { lightest, darkest });
        let failures = hard_to_read(&theme, tones);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
    let white = Some(ImageTones {
        lightest: WHITE,
        darkest: WHITE,
    });
    assert_ne!(theme.role_colors(white), theme.role_colors(None));
}

/// Where nothing reaches 4.5:1, the color that is read best.
#[test]
fn a_theme_nobody_can_read_gets_the_best_there_is() {
    let grounds = [Ground {
        least: 0.02,
        most: 0.4,
    }];
    assert!(worst(&grounds, 0.0) < TEXT_MINIMUM && worst(&grounds, 1.0) < TEXT_MINIMUM);
    for light_ink in [true, false] {
        let end = if light_ink { WHITE } else { BLACK };
        assert_eq!(readable(WISHED.blue, &grounds, light_ink), end);
    }
}

/// The dot of a pill and the choice of a color (F592, F616) are the same
/// color: a mark, seen at 3:1 on the themes of the application.
#[test]
fn the_dots_of_the_roles_are_seen_on_the_themes_of_the_application() {
    let places: [&[Key]; 5] = [
        &[Key::Panel],
        &[Key::Panel, Key::Field],
        &[Key::Card, Key::Field],
        &[Key::Raised],
        &[Key::Raised, Key::Field],
    ];
    for built_in in BuiltIn::ALL {
        let theme = built_in.theme().unwrap();
        let scenes = scene::scenes(&theme, None);
        for (name, color) in named(theme.role_colors(None)) {
            for place in places {
                let judged = Pair {
                    ink: Color::opaque(color),
                    ..pair(&theme, Role::Mark, Key::Text, place)
                };
                let ratio = scene::worst(&judged, &scenes);
                let on = &judged.on;
                assert!(ratio >= 3.0, "{built_in:?} {name} on {on}: {ratio:.2}");
            }
        }
    }
}
