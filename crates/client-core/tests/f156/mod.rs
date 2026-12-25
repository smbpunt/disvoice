//! Rule of the style test (F156): a view contains no
//! style value, only theme values and neutral layout.
//!
//! A hard-coded style value, in non-test code, is:
//!
//! - a call to a GPUI colour function (`rgb(`, `rgba(`, `hsla(`,
//!   `hsl(`, `black(`, `white(`, `red(`, `green(`, `blue(`, `yellow(`,
//!   `transparent_black(`, `transparent_white(`, `opaque_grey(`), whatever
//!   its argument, or its import under another name (`rgb as …`);
//! - a colour or shadow built by hand (`Hsla {`, `Rgba {`,
//!   `BoxShadow {`), a weight or a length built by hand
//!   (`FontWeight(`, `Rems(`, `Pixels(`);
//! - a literal length: `px(`, `rems(` or `relative(` whose argument
//!   starts with a number (`px(12.)`, `relative(-0.5)`, `px(\n8.)`);
//! - `.opacity(` whose argument contains a number, wherever it is
//!   (`.opacity(if x { 0.5 } else { t.opacity.full })`), `.line_height(`
//!   followed by a number;
//! - a named weight (`FontWeight::`);
//! - a font that is not one of the theme (F495): `.font_family(` or `font(`
//!   whose argument has no `font.`, `.family = ` followed by anything else,
//!   `Font {`;
//! - a shadow that is not one of the theme (F490): `.shadow(` whose argument
//!   neither has `shadow.` nor is that of `speaking_halo(`;
//! - a GPUI size shortcut: margin, spacing, dimension,
//!   position, radius, border, underline, text size or shadow followed
//!   by a magnitude (`.p_2()`, `.gap_1p5()`, `.w_8()`, `.top_1()`,
//!   `.text_sm()`, `.rounded_md()`, `.border_1()`, `.text_decoration_1()`,
//!   `.shadow_lg()`…).
//!
//! Neutral layout, allowed, is: `flex`, `flex_1`, `flex_col`,
//! alignment, scrolling, `absolute`, `relative`, and the shortcuts
//! whose magnitude is zero, full or automatic (`w_full`,
//! `size_full`, `h_full`, `min_w_0`, `inset_0`, `top_0`, `w_auto`,
//! `rounded_full` for a circle or a pill, `shadow_none`), as well as
//! fractions (`w_1_2`) and `relative(1.)` (all the room).
//!
//! Still allowed, because they come from the theme or the model: a calculation on
//! a theme value (`.p(t.space.md * 2.)`, outside `.opacity(`), a
//! named length (`px(WIDTH)`, the constant says what it measures) and
//! a computed length (`px(f32::from(…))`, `relative(fraction)`).

pub mod source;

/// Style value found, with its line.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub text: String,
}

/// Fonctions de couleur de GPUI.
const COLORS: [&str; 13] = [
    "rgb",
    "rgba",
    "hsla",
    "hsl",
    "black",
    "white",
    "red",
    "green",
    "blue",
    "yellow",
    "transparent_black",
    "transparent_white",
    "opaque_grey",
];

/// Style types built by hand from their fields.
const STRUCTS: [&str; 4] = ["Hsla", "Rgba", "BoxShadow", "Font"];

/// Weight or length constructors.
const CONSTRUCTORS: [&str; 3] = ["FontWeight", "Rems", "Pixels"];

/// Length functions whose argument must not be a number.
const LENGTHS: [&str; 3] = ["px", "rems", "relative"];

/// Prefixes of GPUI size shortcuts (`styled.rs` and
/// `gpui-macros`), longest to shortest for the same start.
const SHORTCUTS: [&str; 47] = [
    "p",
    "px",
    "py",
    "pt",
    "pb",
    "pl",
    "pr",
    "m",
    "mx",
    "my",
    "mt",
    "mb",
    "ml",
    "mr",
    "gap",
    "gap_x",
    "gap_y",
    "w",
    "h",
    "size",
    "min_w",
    "min_h",
    "max_w",
    "max_h",
    "top",
    "bottom",
    "left",
    "right",
    "inset",
    "rounded",
    "rounded_t",
    "rounded_b",
    "rounded_l",
    "rounded_r",
    "rounded_tl",
    "rounded_tr",
    "rounded_bl",
    "rounded_br",
    "border",
    "border_t",
    "border_b",
    "border_l",
    "border_r",
    "border_x",
    "border_y",
    "shadow",
    "text_decoration",
];

/// Neutral magnitudes of a shortcut.
const NEUTRAL: [&str; 4] = ["0", "full", "auto", "none"];

/// Style values hard-coded in `source`.
pub fn findings(source: &str) -> Vec<Finding> {
    let code = source::code(source);
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(code.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    words(&code)
        .filter(|(start, word)| is_style(&code, *start, word))
        .map(|(start, word)| Finding {
            line: line_starts.partition_point(|&line| line <= start),
            text: shown(word, &code[start + word.len()..]),
        })
        .collect()
}

/// Does the word `word`, at `start` in the code, write a style value?
fn is_style(code: &str, start: usize, word: &str) -> bool {
    let before = code[..start].trim_end();
    let after = code[start + word.len()..].trim_start();
    let method = before.ends_with('.');
    let call = after.starts_with('(');
    let argument = argument(after);
    (call && COLORS.contains(&word))
        || (COLORS.contains(&word) && is_renamed(after))
        || (after.starts_with('{') && STRUCTS.contains(&word) && !is_type_position(before))
        || (call && CONSTRUCTORS.contains(&word))
        || (call && starts_numeric(argument) && LENGTHS.contains(&word) && !is_full(word, argument))
        || (method && call && word == "opacity" && has_number(argument))
        || (method && call && word == "line_height" && starts_numeric(argument))
        || (word == "FontWeight" && after.starts_with("::"))
        || is_font(word, method, after)
        || (method && call && word == "shadow" && !is_theme_shadow(argument))
        || (method && call && is_size_shortcut(word))
        || (method && is_text_size(word))
}

/// A font chosen elsewhere than in the theme. `.font()`, without argument, reads
/// that of a style.
fn is_font(word: &str, method: bool, after: &str) -> bool {
    let of_the_theme = |value: &str| value.contains("font.");
    match word {
        "font_family" => method && !of_the_theme(argument(after)),
        "font" => !method && after.starts_with('(') && !of_the_theme(argument(after)),
        "family" => {
            let value = after
                .strip_prefix('=')
                .filter(|rest| !rest.starts_with('='));
            let value = value.map(|rest| rest.split(';').next().unwrap_or(rest));
            method && value.is_some_and(|value| !of_the_theme(value))
        }
        _ => false,
    }
}

/// One built on the spot is already found by its `BoxShadow {`.
fn is_theme_shadow(argument: &str) -> bool {
    let argument = argument.trim_start();
    ["shadow.", "BoxShadow"]
        .iter()
        .any(|word| argument.contains(word))
        || argument.starts_with("speaking_halo(")
}

/// Text shown for a found value: the word and the beginning of what
/// follows, whitespace tightened.
fn shown(word: &str, after: &str) -> String {
    let start: String = after.chars().take(40).collect();
    let tight = start.split_whitespace().collect::<Vec<_>>().join("");
    format!("{word}{}", tight.chars().take(12).collect::<String>())
}

/// Content of the parentheses that open `after`, line breaks
/// included; empty without parentheses.
fn argument(after: &str) -> &str {
    let Some(inner) = after.strip_prefix('(') else {
        return "";
    };
    let mut depth = 0usize;
    for (at, c) in inner.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return &inner[..at],
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    inner
}

fn starts_numeric(argument: &str) -> bool {
    argument
        .trim_start()
        .trim_start_matches('-')
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit())
}

/// A numeric literal somewhere in the argument.
fn has_number(argument: &str) -> bool {
    words(argument).any(|(_, word)| word.starts_with(|c: char| c.is_ascii_digit()))
}

/// `rgb as colour`: import under another name, which would escape the rest.
fn is_renamed(after: &str) -> bool {
    after
        .strip_prefix("as")
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// `-> Hsla {`, `for Hsla {`, `impl Hsla {`: the type, not a value.
fn is_type_position(before: &str) -> bool {
    before.ends_with("->")
        || words(before).last().is_some_and(|(start, word)| {
            start + word.len() == before.len() && (word == "for" || word == "impl")
        })
}

/// `relative(1.)`: all the room, like `w_full` (text element
/// drawn by hand, `text_input/element.rs`).
fn is_full(word: &str, argument: &str) -> bool {
    word == "relative" && matches!(argument.trim(), "1." | "1.0")
}

/// Named text sizes (`.text_xs()` to `.text_4xl()`, `.text_base()`).
fn is_text_size(word: &str) -> bool {
    const SIZES: [&str; 8] = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl"];
    word.strip_prefix("text_")
        .is_some_and(|size| SIZES.contains(&size))
}

/// Size shortcut with a non-neutral magnitude: a known prefix,
/// `_`, then a number (`2`, `1p5`, `neg_1`) or a size name (`xs` to
/// `3xl`, `px`).
fn is_size_shortcut(word: &str) -> bool {
    SHORTCUTS.iter().any(|prefix| {
        word.strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|size| !NEUTRAL.contains(&size) && is_size(size))
    })
}

fn is_size(size: &str) -> bool {
    const NAMES: [&str; 8] = ["xs", "sm", "md", "lg", "xl", "2xl", "3xl", "px"];
    let size = size.strip_prefix("neg_").unwrap_or(size);
    let number = size
        .split('p')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    NAMES.contains(&size) || (number && size.split('p').count() <= 2)
}

/// Identifiers and numbers of the text, with their position.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let part = c.is_alphanumeric() || c == '_';
        match (start, part) {
            (None, true) => start = Some(index),
            (Some(from), false) => {
                words.push((from, &text[from..index]));
                start = None;
            }
            _ => {}
        }
    }
    words.into_iter()
}
