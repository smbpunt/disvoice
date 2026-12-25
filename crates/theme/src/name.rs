//! Name of a theme and name of its image.

use std::fmt;

use crate::problem::ProblemKind;

/// Greatest length of the name of a theme, in characters.
const MAX_NAME_CHARS: usize = 64;
/// Greatest length of the name of an image, in bytes: that of a file name.
const MAX_FILE_BYTES: usize = 255;

/// Names a theme cannot take: those of Disvoice's own, in both languages,
/// and "System", which stands first in the same menu. Folded.
const RESERVED: [&str; 11] = [
    "clair",
    "light",
    "sombre",
    "dark",
    "neon",
    "noir et rouge",
    "black and red",
    "lignes de lumiere",
    "light lines",
    "systeme",
    "system",
];

/// Name of a theme (F499): 1 to 64 characters on one line, all visible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeName(String);

impl ThemeName {
    /// Name of a theme one imports: not one of those of Disvoice.
    pub(crate) fn imported(text: &str) -> Result<Self, ProblemKind> {
        let name = Self::built_in(text)?;
        if RESERVED.contains(&folded(text).as_str()) {
            return Err(ProblemKind::ReservedName);
        }
        Ok(name)
    }

    /// The same for the themes of Disvoice.
    pub(crate) fn built_in(text: &str) -> Result<Self, ProblemKind> {
        if text.is_empty() || text.chars().nth(MAX_NAME_CHARS).is_some() {
            return Err(ProblemKind::NameLength {
                max: MAX_NAME_CHARS,
            });
        }
        if text.trim() != text || text.chars().any(is_invisible) {
            return Err(ProblemKind::InvisibleName);
        }
        Ok(Self(text.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Name without what the eye barely sees: case, accents, repeated spaces.
fn folded(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words
        .join(" ")
        .to_lowercase()
        .chars()
        .filter(|c| !('\u{300}'..='\u{36F}').contains(c))
        .map(|c| match c {
            'è' | 'é' | 'ê' | 'ë' => 'e',
            other => other,
        })
        .collect()
}

/// Name of an image file, without any path (F502): joined to the folder of
/// the theme, it stays in it on every system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageName(String);

impl ImageName {
    /// The name, if it is that of a plain file.
    pub(crate) fn new(text: &str) -> Option<Self> {
        let refused = |c: char| is_invisible(c) || r#"/\:*?"<>|"#.contains(c);
        let plain = !text.is_empty()
            && text.len() <= MAX_FILE_BYTES
            && text.trim() == text
            // "." and "..", and what Windows drops at the end of a name.
            && !text.ends_with('.')
            && !text.chars().any(refused)
            && !is_device(text);
        plain.then(|| Self(text.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Device of Windows (`CON`, `NUL.png`, `COM1`): opening it waits for a
/// keyboard or a serial port.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return true;
    }
    let number = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    number.is_some_and(|number| {
        let mut digits = number.chars();
        matches!(digits.next(), Some('0'..='9' | '¹' | '²' | '³')) && digits.next().is_none()
    })
}

/// Character that shows nothing, or that moves the text around it: control
/// characters, every blank but the space, Unicode's
/// `Default_Ignorable_Code_Point`, interlinear marks and the empty braille
/// cell.
pub(crate) fn is_invisible(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || matches!(c,
            '\u{AD}'
            | '\u{34F}'
            | '\u{61C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_looks_like_a_built_in_one_is_reserved() {
        for name in [
            "Clair",
            "LIGHT",
            "Sombre",
            "dark",
            "Néon",
            "Ne\u{301}on",
            "neon",
            "Noir  et rouge",
            "Black and Red",
            "Lignes de lumière",
            "Light Lines",
            "Système",
        ] {
            assert_eq!(
                ThemeName::imported(name),
                Err(ProblemKind::ReservedName),
                "{name}"
            );
        }
        for name in ["Néon 2", "Clair de lune", "Darker"] {
            assert!(ThemeName::imported(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn a_name_is_counted_in_characters() {
        assert!(ThemeName::imported(&"é".repeat(64)).is_ok());
        for name in [String::new(), "é".repeat(65)] {
            assert_eq!(
                ThemeName::imported(&name),
                Err(ProblemKind::NameLength { max: 64 })
            );
        }
    }

    #[test]
    fn a_name_has_nothing_invisible() {
        for name in [
            " ",
            " a",
            "a ",
            "a\nb",
            "a\tb",
            "a\u{A0}b",
            "a\u{200B}b",
            "\u{202E}a",
            "\u{2800}",
            "\u{3164}",
            "a\u{E0041}",
            "\u{FEFF}a",
            "a\u{2028}b",
            "a\u{AD}b",
        ] {
            assert_eq!(
                ThemeName::imported(name),
                Err(ProblemKind::InvisibleName),
                "{name:?}"
            );
        }
        for name in ["Jeu d'hiver", "冬", "Ночь", "Fête 🎉"] {
            assert!(ThemeName::imported(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn an_image_name_never_leaves_its_folder() {
        let long = format!("{}.png", "a".repeat(252));
        for name in [
            "",
            ".",
            "..",
            "../fond.png",
            "a/fond.png",
            "/fond.png",
            "a\\fond.png",
            "..\\fond.png",
            "C:fond.png",
            "fond.png:flux",
            "https://exemple.fr/fond.png",
            "~/fond.png",
            "fond.png.",
            "fond.png ",
            " fond.png",
            "fo\0nd.png",
            "fond\u{202E}gnp.exe",
            "NUL",
            "nul.png",
            "con .png",
            "COM1.png",
            "lpt9",
            "COM¹.png",
            "fond?.png",
            long.as_str(),
        ] {
            assert_eq!(ImageName::new(name), None, "{name:?}");
        }
        for name in [
            "fond.png",
            "Mon fond (2).jpg",
            "été.webp",
            "console.png",
            "COM10.png",
        ] {
            assert!(ImageName::new(name).is_some(), "{name}");
        }
    }
}
