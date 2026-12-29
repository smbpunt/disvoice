use super::*;
use crate::built_in::BuiltIn;

const NEW: [BuiltIn; 3] = [BuiltIn::Neon, BuiltIn::BlackAndRed, BuiltIn::LightLines];
const WHITE: Rgb = Rgb::new(255, 255, 255);
const BLACK: Rgb = Rgb::new(0, 0, 0);

/// "Neon" as an imported theme, with some of its text replaced.
fn neon_with(changes: &[(&str, &str)]) -> Theme {
    let mut file = BuiltIn::Neon.source().to_owned();
    for (from, to) in [&[("name = \"Neon\"", "name = \"Test\"")], changes].concat() {
        assert!(file.contains(from), "{from}");
        file = file.replace(from, to);
    }
    Theme::parse(file.as_bytes()).unwrap()
}

const IMAGE: (&str, &str) = (
    "vignette = \"#000000 0%\"\n",
    "vignette = \"#000000 0%\"\nimage = { file = \"fond.png\", veil = \"#0E0F13 60%\" }\n",
);

/// F492: every pair of the client, at the worst place of the backdrop.
#[test]
fn the_new_themes_are_readable_everywhere() {
    let mut failures = Vec::new();
    for built_in in NEW {
        let theme = built_in.theme().unwrap();
        let scenes = scene::scenes(&theme, None);
        let pairs = pairs::pairs(&theme);
        assert!(pairs.len() > 300, "{} pairs", pairs.len());
        for pair in pairs {
            let minimum = match pair.role {
                Role::Text => TEXT_MINIMUM,
                Role::Mark => 3.0,
            };
            let ratio = scene::worst(&pair, &scenes);
            if ratio < minimum {
                let Pair { ink_key, on, .. } = pair;
                failures.push(format!("{built_in:?} {ink_key} on {on}: {ratio:.2}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// F560: the selected text of a message is readable in every theme of
/// Disvoice, on each background a message and its pieces can have.
#[test]
fn the_selected_text_of_a_message_is_readable_in_every_theme() {
    let selection = crate::key::ColorKey::Selection.name();
    for built_in in BuiltIn::ALL {
        let theme = built_in.theme().unwrap();
        let scenes = scene::scenes(&theme, None);
        let selected: Vec<Pair> = pairs::pairs(&theme)
            .into_iter()
            .filter(|pair| pair.on == format!("colors.{selection}"))
            // A field has no panel message under it: only the thread here.
            .filter(|pair| pair.layers.first() == Some(&theme.colors.get(ColorKey::Panel)))
            .collect();
        assert!(selected.len() >= 20, "{built_in:?}: {}", selected.len());
        let worst = selected
            .iter()
            .map(|pair| scene::worst(pair, &scenes))
            .fold(f64::INFINITY, f64::min);
        println!("{built_in:?}: selected text at {worst:.2} at worst");
        assert!(worst >= TEXT_MINIMUM, "{built_in:?}: {worst:.2}");
    }
}

/// F560, F501: a theme of a server or an imported one, whose selection hides
/// the text, is warned about.
#[test]
fn a_selection_that_hides_a_message_is_warned_about() {
    let hiding = neon_with(&[("selection = \"#F2D54B 28%\"", "selection = \"#FFFFFF 95%\"")]);
    let warnings = hiding.contrast_warnings(None);
    let text = warnings.iter().find(|w| w.text == "colors.text").unwrap();
    assert_eq!(text.on, "colors.selection");
    // On a code or a revealed spoiler alone, where a field has nothing.
    let code = neon_with(&[
        ("field = \"#1B1C22\"", "field = \"#000000\""),
        ("selection = \"#F2D54B 28%\"", "selection = \"#F2D54B 34%\""),
    ]);
    let warnings = code.contrast_warnings(None);
    assert!(warnings.iter().any(|w| w.on == "colors.selection"));
}

/// F490, F492: the texts the halo and the shadow of a panel reach are judged on
/// them, and nothing is asked of a shadow that is not drawn.
#[test]
fn the_halo_and_the_shadow_of_a_panel_count() {
    let judged = |theme: &Theme, on: &str| {
        let pairs = pairs::pairs(theme).into_iter();
        pairs.filter(|pair| pair.on == on).count()
    };
    let lines = BuiltIn::LightLines.theme().unwrap();
    assert!(judged(&lines, "shadows.speaking") > 0 && judged(&lines, "shadows.panel") > 0);
    let light = BuiltIn::Light.theme().unwrap();
    assert_eq!(judged(&light, "shadows.speaking"), 0);
    assert_eq!(judged(&light, "shadows.panel"), 0);
    let halo = neon_with(&[(
        "speaking = { color = \"#F2D54B 28%\"",
        "speaking = { color = \"#F2D54B 90%\"",
    )]);
    let warnings = halo.contrast_warnings(None);
    let muted = warnings.iter().find(|w| w.text == "colors.muted");
    assert_eq!(muted.unwrap().on, "shadows.speaking");
    let panel = neon_with(&[(
        "panel = { color = \"#000000 0%\", y = 0, blur = 0,",
        "panel = { color = \"#ECEAE3 90%\", y = 0, blur = 24,",
    )]);
    let warnings = panel.contrast_warnings(None);
    let text = warnings.iter().find(|w| w.text == "colors.text");
    assert_eq!(text.unwrap().on, "shadows.panel");
}

#[test]
fn only_light_is_not_dark() {
    let dark = BuiltIn::ALL.map(|theme| theme.theme().unwrap().is_dark());
    assert_eq!(dark, [false, true, true, true, true]);
}

/// F501: a theme that follows F492 gives no warning.
#[test]
fn a_readable_theme_has_no_warning() {
    for built_in in NEW {
        assert_eq!(built_in.theme().unwrap().contrast_warnings(None), []);
    }
}

#[test]
fn the_ratio_is_that_of_wcag() {
    let ratio = |a, b| {
        let light = |color| scene::luminance(scene::shade(color));
        scene::ratio(light(a), light(b))
    };
    assert!((ratio(BLACK, WHITE) - 21.0).abs() < 1e-9);
    assert!((ratio(WHITE, WHITE) - 1.0).abs() < 1e-9);
    // #767676 on white, the usual example of 4.54.
    let gray = Rgb::new(0x76, 0x76, 0x76);
    assert!((ratio(gray, WHITE) - 4.54).abs() < 0.005);
}

/// F501: one warning for each color, with the worst of its places.
#[test]
fn a_color_gives_one_warning_with_its_worst_place() {
    let theme = neon_with(&[("faint = \"#989CAC\"", "faint = \"#70747F\"")]);
    let warnings = theme.contrast_warnings(None);
    let [warning] = warnings.as_slice() else {
        panic!("{warnings:?}");
    };
    assert_eq!(warning.text, "colors.faint");
    assert_eq!(warning.on, "colors.selected");
    let scenes = scene::scenes(&theme, None);
    let pairs = pairs::pairs(&theme).into_iter();
    let faint = pairs.filter(|pair| pair.ink_key == "colors.faint");
    let ratios = faint.map(|pair| scene::worst(&pair, &scenes));
    assert_eq!(warning.ratio, ratios.fold(f64::INFINITY, f64::min));
}

/// F501: initials count too, badges and rings do not.
#[test]
fn only_texts_give_warnings() {
    let theme = neon_with(&[
        ("ink = \"#D9DAE0\"", "ink = \"#23242C\""),
        ("online = \"#5CC98F\"", "online = \"#0E0F13\""),
        ("speaking_ring = \"#F2D54B\"", "speaking_ring = \"#0E0F13\""),
    ]);
    let warnings = theme.contrast_warnings(None);
    let texts: Vec<&str> = warnings.iter().map(|w| w.text.as_str()).collect();
    let expected = ["coral", "periwinkle", "green", "sand", "violet"];
    assert_eq!(texts, expected.map(|tint| format!("avatars.{tint}.ink")));
    assert!(warnings.iter().all(|warning| warning.ratio == 1.0));
}

/// F501: translucent layers, blobs and vignette each change the result.
#[test]
fn the_backdrop_counts() {
    let blob = [
        ("#F2D54B 14%", "#F2D54B 90%"),
        ("#F2D54B 7%", "#F2D54B 45%"),
    ];
    let warned = |theme: &Theme| !theme.contrast_warnings(None).is_empty();
    assert!(warned(&neon_with(&blob)));
    // The same blob, itself barely opaque.
    let faded = [&blob[..], &[("opacity = 100", "opacity = 10")]].concat();
    assert!(!warned(&neon_with(&faded)));
    // The same behind panels nothing goes through still shows at the bare
    // places.
    let white_edges = ("vignette = \"#000000 0%\"", "vignette = \"#FFFFFF 60%\"");
    assert!(warned(&neon_with(&[white_edges])));
    assert!(warned(&neon_with(&[(
        "\"#17181E 86%\"",
        "\"#FFFFFF 50%\""
    )])));
}

/// F501: the image counts at its lightest and its darkest, under its veil.
#[test]
fn the_image_counts_under_its_veil() {
    let theme = neon_with(&[IMAGE]);
    let tones = |lightest, darkest| Some(ImageTones { lightest, darkest });
    assert_eq!(theme.contrast_warnings(None), []);
    assert_eq!(theme.contrast_warnings(tones(BLACK, BLACK)), []);
    assert!(!theme.contrast_warnings(tones(WHITE, WHITE)).is_empty());
    assert!(!theme.contrast_warnings(tones(WHITE, BLACK)).is_empty());
    let veiled = neon_with(&[IMAGE, ("#0E0F13 60%", "#0E0F13 100%")]);
    assert_eq!(veiled.contrast_warnings(tones(WHITE, BLACK)), []);
}

/// A gray text reads on black and on white, not on all that is between.
#[test]
fn a_text_between_two_tones_vanishes() {
    let gray = [
        IMAGE,
        ("#0E0F13 60%", "#808080 30%"),
        ("\nmuted = \"#A9ACB8\"", "\nmuted = \"#808080\""),
    ];
    let theme = neon_with(&gray);
    let tones = ImageTones {
        lightest: WHITE,
        darkest: BLACK,
    };
    let warnings = theme.contrast_warnings(Some(tones));
    let muted = warnings.iter().find(|w| w.text == "colors.muted").unwrap();
    assert_eq!(muted.ratio, 1.0);
}

/// Colors of the backdrop with two blobs, given by their anchor, place and
/// side.
fn shades_of_two(blobs: [(&str, i32, i32); 2]) -> usize {
    let source = BuiltIn::Neon.source().replace("\"Neon\"", "\"Test\"");
    let mut file = source
        .split("\n[[backdrop.blobs]]")
        .next()
        .unwrap()
        .to_owned();
    for (anchor, x, side) in blobs {
        file += &format!(
            "\n[[backdrop.blobs]]\nanchor = \"{anchor}\"\nx = {x}\ny = 0\nwidth = {side}\n\
             height = {side}\nopacity = 100\nblur = 0\ndrift = 0\nstops = [\n\
             {{ color = \"#FFFFFF 20%\", at = 0 }},\n{{ color = \"#FFFFFF 10%\", at = 50 }},\n\
             {{ color = \"#FFFFFF 0%\", at = 100 }},\n]\n"
        );
    }
    let theme = Theme::parse(file.as_bytes()).unwrap();
    scene::scenes(&theme, None)[0].len()
}

/// Two blobs add up if a window of the client brings them together.
#[test]
fn blobs_add_up_where_they_can_meet() {
    // Bare and three stops of each, then the nine meetings.
    const APART: usize = 7;
    const TOGETHER: usize = 16;
    for (blobs, expected) in [
        ([("top_left", 0, 300), ("top_left", 0, 300)], TOGETHER),
        ([("top_left", 0, 300), ("top_left", 300, 300)], APART),
        ([("top_left", 0, 300), ("top_right", 0, 300)], APART),
        ([("top_left", 0, 500), ("top_right", 0, 500)], TOGETHER),
        ([("top_left", 0, 300), ("bottom_right", 0, 300)], APART),
        ([("top_left", 0, 300), ("top_center", 0, 300)], TOGETHER),
        ([("top_left", 0, 200), ("top_center", 0, 200)], APART),
        ([("top_left", 0, 700), ("bottom_left", 0, 700)], TOGETHER),
        // Side by side in the smallest window, they cross as it grows.
        ([("top_left", 700, 100), ("top_right", 600, 100)], TOGETHER),
        ([("top_right", 600, 100), ("top_left", 700, 100)], TOGETHER),
        ([("top_left", 700, 100), ("top_center", 0, 100)], TOGETHER),
        ([("top_center", -200, 100), ("top_right", 0, 100)], APART),
    ] {
        assert_eq!(shades_of_two(blobs), expected, "{blobs:?}");
    }
}

/// Every layer the client puts under a text is one that can hide it.
#[test]
fn a_text_is_judged_on_all_that_is_under_it() {
    let warned = |changes: &[(&str, &str)], text: &str| {
        let warnings = neon_with(changes).contrast_warnings(None);
        warnings.into_iter().find(|w| w.text == text)
    };
    // A mention nothing sets apart, in the message that mentions me.
    let chip = [
        (
            "mention_chip = \"#262C40\"",
            "mention_chip = \"#FFFFFF 0%\"",
        ),
        ("mentioned = \"#F2D54B 8%\"", "mentioned = \"#B9C6F2\""),
    ];
    let mention = warned(&chip, "colors.mention_ink").unwrap();
    assert_eq!(mention.ratio, 1.0);
    // The scrim under a modal window that lets it through.
    let modal = [
        ("raised = \"#1B1C22 97%\"", "raised = \"#1B1C22 20%\""),
        ("overlay = \"#000000 62%\"", "overlay = \"#FFFFFF 90%\""),
    ];
    assert!(warned(&modal[..1], "colors.text").is_none());
    assert!(warned(&modal, "colors.text").is_some());
    // The selection in a field of a card.
    let field = [
        ("card = \"#1B1C22\"", "card = \"#5A5A5A\""),
        ("field = \"#1B1C22\"", "field = \"#000000 0%\""),
        ("selection = \"#F2D54B 28%\"", "selection = \"#FFFFFF 15%\""),
    ];
    let selected = warned(&field, "colors.text").unwrap();
    assert_eq!(selected.on, "colors.selection");
}

/// F501: the lightest and the darkest are those of the eye, not of the sum of
/// the components.
#[test]
fn the_tones_of_an_image_are_its_extremes_to_the_eye() {
    let (blue, green) = (Rgb::new(0, 0, 255), Rgb::new(0, 200, 0));
    let grey = Rgb::new(70, 70, 70);
    let tones = ImageTones::of([grey, blue, green, grey]);
    let expected = ImageTones {
        lightest: green,
        darkest: grey,
    };
    assert_eq!(tones, Some(expected));
    let alone = ImageTones::of([blue]).unwrap();
    assert_eq!((alone.lightest, alone.darkest), (blue, blue));
    assert_eq!(ImageTones::of([]), None);
}
