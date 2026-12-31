//! What counts as displayable text (F187), and the exemptions, all
//! named here. A literal is displayable if it contains a letter once
//! the `format!` placeholders (and those of `chrono` in
//! a date format) are removed, and it is neither a key, nor an environment
//! variable name, nor a web address, nor a name of the list below.
//! In a display position ([`is_shown`]) or in a date format, only the list of names
//! exempts it: a lone lowercase word there is a text.

use std::path::Path;

use super::position::Call;

/// Attributes whose strings are not displayed as they are:
/// `#[error]` messages (a displayed error goes through `ErrorText`, which
/// takes that message in French and has its English, F188) and names of
/// `serde` types or functions.
pub const ATTRIBUTES: [&str; 2] = ["error", "serde"];

/// Log macros (`tracing`), which are not translated (F189).
pub const MACROS: [&str; 5] = ["trace", "debug", "info", "warn", "error"];

/// Fonts named by `.font_family(…)`.
const FONTS: [&str; 1] = ["Menlo"];

/// Only file whose `anyhow` context (`.context(…)`) is exempted:
/// launch errors, written to standard error before any
/// window, like the logs (F189).
const LAUNCH: &str = "crates/client/src/main.rs";

/// Methods that receive a `chrono` date format (`%Y`, `%H`…).
const DATE_FORMATS: [&str; 2] = ["render", "format"];

/// Functions of `views/widgets.rs` and `views/controls.rs` whose first
/// argument is the element identifier and the second its label.
const WIDGETS: [&str; 7] = [
    "button",
    "link",
    "link_on",
    "chip",
    "danger_chip",
    "toggle",
    "tab",
];

/// Proper names, units, log format levels and texts never
/// displayed, as they are in all languages.
pub const NAMES: [&str; 31] = [
    // Name of the application and its licence (F147).
    "Disvoice",
    "AGPL-3.0-or-later",
    // Theme fonts (F159, F192, F495): those of the interface, of the message
    // code and of the serif titles, embedded, and the monospace one of each system
    // (`theme/typefaces.rs`).
    "Geist",
    "Geist Mono",
    "Instrument Serif",
    "Menlo",
    "Consolas",
    "DejaVu Sans Mono",
    // Systems, in "About" (F147).
    "macOS",
    "Windows",
    "Linux",
    // Units of the sliders and of the bitrate (F20, F23, F26).
    "dB",
    "dBFS",
    "kbit/s",
    // Levels read in the lines of the log file (F64).
    "TRACE",
    "DEBUG",
    "INFO",
    "WARN",
    "ERROR",
    // GPUI keyboard contexts: main window, then the input fields:
    // single-line field, multi-line writing area.
    "Root",
    "TextInput",
    "Multiline",
    "TextInput Multiline",
    "TextInput InlineEdit",
    "TextInput && !InlineEdit",
    "SettingsPage",
    "AdminPage",
    "MemberCard",
    "AdminQuestion",
    "ServerPhoto",
    // `serde` refusal of a saved window rectangle: the tolerant
    // reading of `audio.json` swallows it, it is never displayed.
    "empty rectangle",
];

/// Position of a literal, for the display rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Display position ([`is_shown`]).
    Shown,
    /// Format de date `chrono` ([`is_date_format`]).
    DateFormat,
    /// Toute autre position.
    Other,
}

/// Argument exempted by its position, in file `file`: GPUI keyboard
/// context, known font name, launch `anyhow` context.
pub fn is_exempt(call: &Call, literal: &str, file: &Path) -> bool {
    call.is_method("key_context")
        || (call.is_method("font_family") && FONTS.contains(&literal))
        || (call.is_method("context") && file.ends_with(LAUNCH))
}

/// Argument of a call that receives a `chrono` date format.
pub fn is_date_format(call: &Call) -> bool {
    call.method && DATE_FORMATS.contains(&call.name.as_str())
}

/// View components that display their first arguments, with their
/// number: titles, captions, paragraphs, field labels.
const TEXT_COMPONENTS: [(&str, usize); 11] = [
    ("caption", 1),
    ("heading", 1),
    ("section_label", 1),
    ("paragraph", 1),
    ("two_tone", 2),
    ("card", 1),
    ("labeled", 1),
    ("section", 1),
    ("centered", 2),
    ("confirm", 1),
    ("fingerprint_line", 1),
];

/// Methods that display their first argument: waiting text of a
/// field, window title.
const TEXT_METHODS: [&str; 2] = ["set_placeholder", "set_window_title"];

/// Display position: child of an element, component that displays
/// text, tooltip, widget label (its second argument or
/// beyond).
pub fn is_shown(call: &Call) -> bool {
    call.is_method("child")
        || TEXT_COMPONENTS
            .iter()
            .any(|(name, count)| call.is_function(name) && call.arg < *count)
        || (call.arg == 0 && TEXT_METHODS.iter().any(|name| call.is_method(name)))
        || call.is_associated("Tooltip", "text")
        || (is_widget(call) && call.arg >= 1)
}

/// `SharedString::from(…)`, called at position `outer`, displays its
/// argument, except when the string serves as an identifier: argument of
/// `.id(…)`, of `.group(…)` or first argument of a widget.
pub fn shared_string_is_shown(outer: Option<&Call>) -> bool {
    !outer.is_some_and(|call| {
        call.is_method("id") || call.is_method("group") || (is_widget(call) && call.arg == 0)
    })
}

fn is_widget(call: &Call) -> bool {
    WIDGETS.iter().any(|name| call.is_function(name))
}

/// Is the literal an interface text? `place` says where it is.
pub fn is_display_text(literal: &str, place: Place) -> bool {
    let text = without_placeholders(literal, place == Place::DateFormat);
    let text = text.trim();
    let has_letter = text.chars().any(char::is_alphabetic);
    let plain = !is_key(text) && !is_env_var(text) && !is_url(text);
    has_letter && !NAMES.contains(&text) && (place != Place::Other || plain)
}

/// Removes the `{…}` placeholders of `format!`, and the `%x` of `chrono`
/// in a date format.
fn without_placeholders(literal: &str, date: bool) -> String {
    let mut out = String::new();
    let mut chars = literal.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '{' => {
                for inner in chars.by_ref() {
                    if inner == '}' {
                        break;
                    }
                }
            }
            '%' if date => {
                chars.next();
            }
            c => out.push(c),
        }
    }
    out
}

/// Key: lowercase ASCII, digits and `-_./`, no whitespace or accent.
/// It is the form of GPUI element identifiers, keys, file names
/// and icon paths. A word displayed alone in lowercase
/// has that form too: it is only found in display position
/// ([`Place::Shown`]).
fn is_key(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_./".contains(c))
}

/// Environment variable name: capitals and digits, words joined
/// by `_` (at least two words, so as not to exempt "CANAUX").
fn is_env_var(text: &str) -> bool {
    let mut words = text.split('_');
    let all_caps = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    text.contains('_') && words.all(all_caps)
}

/// Web address, no whitespace.
fn is_url(text: &str) -> bool {
    (text.starts_with("https://") || text.starts_with("http://"))
        && !text.contains(char::is_whitespace)
}
