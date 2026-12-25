//! From the tables of the file to a [`Theme`]. Each function reads all its
//! keys before it gives up: all the problems are listed (F500).

use super::NamedImage;
use super::section::Section;
use crate::color::{Color, Rgb};
use crate::key::{ColorKey, Colors};
use crate::name::{ImageName, ThemeName};
use crate::problem::{Log, ProblemKind};
use crate::theme::{
    Avatar, Backdrop, BackdropImage, Blob, Fonts, Horizon, Pattern, Shadow, Shadows, Stop, Stops,
    Theme, Tints, VEIL_MINIMUM,
};

/// Names a file may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Names {
    /// Any but those of the themes of Disvoice.
    Imported,
    /// Those too.
    BuiltIn,
}

/// The theme, if nothing lacks, and the image it names in any case.
pub(super) fn theme(
    root: &Section,
    names: Names,
    log: &mut Log,
) -> (Option<Theme>, Option<NamedImage>) {
    // Only its bounds: the format of the file is already known.
    let format = root.integer::<1, { crate::FORMAT as i32 }>("format", log);
    let name = root.text("name", log, |text| match names {
        Names::Imported => ThemeName::imported(text),
        Names::BuiltIn => ThemeName::built_in(text),
    });
    let colors = root.section("colors", log).and_then(|s| colors(&s, log));
    let avatars = root
        .section("avatars", log)
        .and_then(|s| tints(|tint| avatar(&s, tint, log)));
    let folders = root
        .section("folders", log)
        .and_then(|s| tints(|tint| s.opaque(tint, log)));
    let fonts = root.section("fonts", log).and_then(|s| fonts(&s, log));
    let shadows = root.section("shadows", log).and_then(|s| shadows(&s, log));
    let (backdrop, image) = match root.section("backdrop", log) {
        Some(section) => backdrop(&section, log),
        None => (None, None),
    };
    let theme = || {
        format?;
        Some(Theme {
            name: name?,
            colors: colors?,
            avatars: avatars?,
            folders: folders?,
            fonts: fonts?,
            shadows: shadows?,
            backdrop: backdrop?,
        })
    };
    (theme(), image)
}

fn colors(section: &Section, log: &mut Log) -> Option<Colors> {
    let read = ColorKey::ALL.map(|key| match key {
        // Nothing is under it.
        ColorKey::Background => section.opaque(key.name(), log).map(Color::opaque),
        _ => section.color(key.name(), log),
    });
    let mut colors = [Color::opaque(Rgb::new(0, 0, 0)); ColorKey::ALL.len()];
    for (color, read) in colors.iter_mut().zip(read) {
        *color = read?;
    }
    Some(Colors::new(colors))
}

/// The five tints, each read by `read` from its name.
fn tints<T>(mut read: impl FnMut(&str) -> Option<T>) -> Option<Tints<T>> {
    let coral = read("coral");
    let periwinkle = read("periwinkle");
    let green = read("green");
    let sand = read("sand");
    let violet = read("violet");
    Some(Tints {
        coral: coral?,
        periwinkle: periwinkle?,
        green: green?,
        sand: sand?,
        violet: violet?,
    })
}

fn avatar(avatars: &Section, tint: &str, log: &mut Log) -> Option<Avatar> {
    let section = avatars.section(tint, log)?;
    let fill = section.opaque("fill", log);
    let ink = section.opaque("ink", log);
    Some(Avatar {
        fill: fill?,
        ink: ink?,
    })
}

fn fonts(section: &Section, log: &mut Log) -> Option<Fonts> {
    let title = section.choice("title", log);
    let section_title = section.choice("section", log);
    Some(Fonts {
        title: title?,
        section: section_title?,
    })
}

fn shadows(section: &Section, log: &mut Log) -> Option<Shadows> {
    let mut read = |name| section.section(name, log).and_then(|s| shadow(&s, log));
    let panel = read("panel");
    let card = read("card");
    let floating = read("floating");
    let speaking = read("speaking");
    Some(Shadows {
        panel: panel?,
        card: card?,
        floating: floating?,
        speaking: speaking?,
    })
}

fn shadow(section: &Section, log: &mut Log) -> Option<Shadow> {
    let color = section.color("color", log);
    let y = section.integer("y", log);
    let blur = section.integer("blur", log);
    let spread = section.integer("spread", log);
    Some(Shadow {
        color: color?,
        y: y?,
        blur: blur?,
        spread: spread?,
    })
}

fn backdrop(section: &Section, log: &mut Log) -> (Option<Backdrop>, Option<NamedImage>) {
    let grain = section.choice("grain", log);
    let grid = section.section("grid", log).and_then(|s| pattern(&s, log));
    let lines = section.section("lines", log).and_then(|s| pattern(&s, log));
    let horizon = section
        .section("horizon", log)
        .and_then(|s| horizon(&s, log));
    let vignette = section.color("vignette", log);
    let blobs = section
        .sections("blobs", log)
        .and_then(|sections| all(sections.iter().map(|s| blob(s, log))));
    let reported = log.problems.len();
    let (image, named) = match section.section("image", log) {
        Some(section) => image(&section, log),
        None => (None, None),
    };
    // Absent, or read: a wrong one is not an absent one.
    let image = (log.problems.len() == reported).then_some(image);
    let backdrop = || {
        Some(Backdrop {
            grain: grain?,
            grid: grid?,
            lines: lines?,
            horizon: horizon?,
            vignette: vignette?,
            blobs: blobs?,
            image: image?,
        })
    };
    (backdrop(), named)
}

/// All the values if none lacks; every one is read in any case.
fn all<T>(values: impl Iterator<Item = Option<T>>) -> Option<Vec<T>> {
    let values: Vec<Option<T>> = values.collect();
    values.into_iter().collect()
}

fn pattern(section: &Section, log: &mut Log) -> Option<Pattern> {
    let color = section.color("color", log);
    let step = section.integer("step", log);
    Some(Pattern {
        color: color?,
        step: step?,
    })
}

fn horizon(section: &Section, log: &mut Log) -> Option<Horizon> {
    let color = section.color("color", log);
    let bottom = section.integer("bottom", log);
    Some(Horizon {
        color: color?,
        bottom: bottom?,
    })
}

fn blob(section: &Section, log: &mut Log) -> Option<Blob> {
    let anchor = section.choice("anchor", log);
    let x = section.integer("x", log);
    let y = section.integer("y", log);
    let width = section.integer("width", log);
    let height = section.integer("height", log);
    let opacity = section.percent("opacity", log);
    let blur = section.integer("blur", log);
    let drift = section.integer("drift", log);
    let stops = stops(section, log);
    Some(Blob {
        anchor: anchor?,
        x: x?,
        y: y?,
        width: width?,
        height: height?,
        opacity: opacity?,
        blur: blur?,
        drift: drift?,
        stops: stops?,
    })
}

fn stops(blob: &Section, log: &mut Log) -> Option<Stops> {
    let sections = blob.sections("stops", log)?;
    let stops = all(sections.iter().map(|section| {
        let color = section.color("color", log);
        let at = section.percent("at", log);
        Some(Stop {
            color: color?,
            at: at?,
        })
    }))?;
    let stops: [Stop; 3] = stops.try_into().ok()?;
    let ordered = Stops::new(stops);
    if ordered.is_none() {
        blob.refuse("stops", ProblemKind::StopsOutOfOrder, log);
    }
    ordered
}

fn image(section: &Section, log: &mut Log) -> (Option<BackdropImage>, Option<NamedImage>) {
    let file = section.text("file", log, |text| {
        ImageName::new(text).ok_or(ProblemKind::BadImageName)
    });
    let veil = section.text("veil", log, |text| {
        let veil = Color::parse(text).ok_or(ProblemKind::BadColor)?;
        let thick = veil.opacity.get() >= VEIL_MINIMUM;
        let min = VEIL_MINIMUM;
        thick
            .then_some(veil)
            .ok_or(ProblemKind::VeilTooLight { min })
    });
    let named = file.clone().map(|file| NamedImage {
        file,
        line: section.line_where("file", log),
    });
    let image = || {
        Some(BackdropImage {
            file: file?,
            veil: veil?,
        })
    };
    (image(), named)
}
