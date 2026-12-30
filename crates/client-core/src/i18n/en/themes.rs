//! Themes, in English.

use disvoice_theme::{
    ImageProblem, MAX_IMAGE_BYTES, MAX_IMAGE_PIXELS, MAX_THEME_BYTES, Problem, ProblemKind,
    ValueType,
};

use crate::app::{ImportRefusal, MAX_IMPORTED, ThemeFault, ThemeWarningView};
use crate::i18n::themes::{ThemeLabel, ThemeText};

pub(crate) fn label(label: ThemeLabel) -> &'static str {
    match label {
        ThemeLabel::Import => "Import a theme",
        ThemeLabel::Importing => "Importing the theme…",
        ThemeLabel::Replace => "Replace",
        ThemeLabel::ImportedTitle => "Imported themes",
        ThemeLabel::Unnamed => "Imported theme",
        ThemeLabel::Gone => "This theme is no longer in the Disvoice folder.",
        ThemeLabel::FixedBackdrop => "Fixed background",
        ThemeLabel::IgnoreServerThemes => "Ignore server themes",
        ThemeLabel::Preview => "Preview",
        ThemeLabel::SampleTitle => "Good evening",
        ThemeLabel::SampleSection => "Channels",
        ThemeLabel::SampleBody => "The text of a message.",
        ThemeLabel::SampleDetail => "A date, a caption.",
        ThemeLabel::SampleLink => "A link",
        ThemeLabel::SampleButton => "Button",
    }
}

pub(crate) fn text(text: ThemeText<'_>) -> String {
    match text {
        ThemeText::AskReplace(name) => format!(
            "You already have a theme named “{name}”. Replace it with the one you are importing?"
        ),
        ThemeText::RemoveHint(Some(name)) => {
            format!("Remove “{name}”. The file you imported is not deleted.")
        }
        ThemeText::RemoveHint(None) => {
            "Remove this theme. The file you imported is not deleted.".to_owned()
        }
        ThemeText::NotRemoved(why) => format!("This theme could not be removed: {why}"),
        ThemeText::Imported(Some(name)) => format!("“{name}” is imported and applied."),
        ThemeText::Imported(None) => "The theme is imported and applied.".to_owned(),
        ThemeText::HardToRead(count) => {
            let texts = match count {
                1 => "One text is".to_owned(),
                count => format!("{count} texts are"),
            };
            format!(
                "{texts} hard to read. The theme works all the same; to fix it, change these \
                 colors in the file and import it again."
            )
        }
        ThemeText::Refused(refusal) => refused(refusal),
        ThemeText::Place(problem) => place(problem),
        ThemeText::Problem(kind) => problem(kind),
        ThemeText::MoreProblems(1) => "And 1 more problem.".to_owned(),
        ThemeText::MoreProblems(count) => format!("And {count} more problems."),
        ThemeText::Warning(warning) => contrast(warning),
        ThemeText::FaultInMenu(fault) => fault_in_menu(fault).to_owned(),
        ThemeText::Fault(fault) => self::fault(fault),
        ThemeText::NotApplied(why) => {
            format!("{why} Meanwhile, “System” applies; your choice is kept.")
        }
    }
}

fn refused(refusal: &ImportRefusal) -> String {
    let why = match refusal {
        ImportRefusal::Unreadable(why) => format!("Disvoice cannot read this file ({why})."),
        ImportRefusal::NotAFile => "What you chose is not a file.".to_owned(),
        ImportRefusal::Invalid(rejected) => {
            match rejected.problems().len().saturating_add(rejected.more()) {
                1 => "1 problem to fix in the file.".to_owned(),
                count => format!("{count} problems to fix in the file."),
            }
        }
        ImportRefusal::Full => format!(
            "You already have {MAX_IMPORTED} imported themes, the maximum. Remove one, then try \
             again."
        ),
        ImportRefusal::NotPrepared => {
            "Disvoice failed to prepare it; the file is not to blame. Try again.".to_owned()
        }
        ImportRefusal::NotKept(why) => format!("Disvoice could not save it to the disk ({why})."),
    };
    format!("The theme is not imported, nothing has changed. {why}")
}

fn place(Problem { line, key, .. }: &Problem) -> String {
    match (line, key.as_str()) {
        (Some(line), "") => format!("Line {line}"),
        (Some(line), key) => format!("Line {line}, {key}"),
        (None, "") => "The whole file".to_owned(),
        (None, key) => key.to_owned(),
    }
}

const MALFORMED: &str = "The file is badly written here: missing quote, bracket or \
             brace, key written twice, text over several lines, or file not saved in UTF-8.";

const UNKNOWN_KEY: &str =
    "Disvoice does not know this key. Check its spelling and its place in the file.";

fn problem(kind: &ProblemKind) -> String {
    match kind {
        ProblemKind::TooHeavy => format!(
            "The file is over {} KiB. Remove some comments.",
            MAX_THEME_BYTES / 1024
        ),
        ProblemKind::Malformed => MALFORMED.to_owned(),
        ProblemKind::NewerFormat => {
            "This theme was made for a newer version of Disvoice. Update Disvoice.".to_owned()
        }
        ProblemKind::MissingKey => "This key is missing. Add it with its value.".to_owned(),
        ProblemKind::UnknownKey => UNKNOWN_KEY.to_owned(),
        ProblemKind::WrongType { expected } => wrong_type(*expected).to_owned(),
        ProblemKind::BadColor => "Badly written color. Write it like \"#F2D54B\" or \"#F2D54B \
             72%\", with a single space."
            .to_owned(),
        ProblemKind::NotOpaque => "This color must be solid: remove the percentage.".to_owned(),
        ProblemKind::VeilTooLight { min } => {
            format!("The veil over the image is too light: use at least {min}%.")
        }
        ProblemKind::OutOfRange { min, max } => {
            format!("This number must be between {min} and {max}.")
        }
        ProblemKind::WrongCount { min, max } if min == max => format!("There must be {max}."),
        ProblemKind::WrongCount { min, max } => {
            format!("There must be between {min} and {max}.")
        }
        ProblemKind::UnknownChoice { choices } => {
            format!("Unknown word. Choose one of: {}.", choices.join(", "))
        }
        ProblemKind::StopsOutOfOrder => {
            "The “at” numbers must increase from one color to the next.".to_owned()
        }
        ProblemKind::NameLength { max } => {
            format!("The name of the theme must have 1 to {max} characters.")
        }
        ProblemKind::InvisibleName => "The name of the theme has an invisible character, or \
             starts or ends with a space."
            .to_owned(),
        ProblemKind::ReservedName => {
            "This is the name of a theme of Disvoice. Choose another one.".to_owned()
        }
        ProblemKind::BadImageName => "Write only the name of the image file, without a folder, \
             an address or a forbidden character."
            .to_owned(),
        ProblemKind::Image(image) => self::image(*image),
    }
}

fn wrong_type(expected: ValueType) -> &'static str {
    match expected {
        ValueType::Text => "A text is needed, between straight quotes.",
        ValueType::Integer => "A whole number is needed, without quotes or decimals.",
        ValueType::Table => "A group of keys is needed, not a single value.",
        ValueType::Tables => "A list of groups of keys is needed, between brackets.",
    }
}

fn image(problem: ImageProblem) -> String {
    match problem {
        ImageProblem::Missing => "Image not found or unreadable. Put it next to the theme file, \
             under this exact name; a shortcut to it is not enough."
            .to_owned(),
        ImageProblem::NotAnImage => {
            "This file is not a PNG, JPEG or WebP image, or it is damaged.".to_owned()
        }
        ImageProblem::TooHeavy => {
            format!("This image is over {} MiB.", MAX_IMAGE_BYTES / 1024 / 1024)
        }
        ImageProblem::TooManyPixels => format!(
            "This image is over {} million pixels.",
            MAX_IMAGE_PIXELS / 1_000_000
        ),
    }
}

fn contrast(warning: &ThemeWarningView) -> String {
    let ground = match warning.ground() {
        Some(key) => format!("on {key}"),
        None => "on the black around a video".to_owned(),
    };
    let (units, tenths) = (warning.tenths / 10, warning.tenths % 10);
    format!("Contrast of {units}.{tenths} to 1 {ground}; at least 4.5 is needed.")
}

fn fault_in_menu(fault: ThemeFault) -> &'static str {
    match fault {
        ThemeFault::Damaged => "Damaged file",
        ThemeFault::TooHeavy => "File too heavy",
        ThemeFault::NewerFormat => "Newer version",
        ThemeFault::TooMany => "One too many",
    }
}

fn fault(fault: ThemeFault) -> String {
    match fault {
        ThemeFault::Damaged => "The file kept by Disvoice is damaged or unreadable. Import this \
             theme again, or remove it."
            .to_owned(),
        ThemeFault::TooHeavy => "The file kept by Disvoice is abnormally heavy. Import this \
             theme again, or remove it."
            .to_owned(),
        ThemeFault::NewerFormat => "This theme was imported by a newer version of Disvoice. \
             Update Disvoice, or remove it."
            .to_owned(),
        ThemeFault::TooMany => format!(
            "There are more than {MAX_IMPORTED} imported themes, the maximum. Remove one, then \
             restart Disvoice."
        ),
    }
}
