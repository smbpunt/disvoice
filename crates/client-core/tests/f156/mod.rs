//! Règle du test de style (F156) : une vue ne contient aucune valeur de
//! style, seulement des valeurs du thème et de la mise en page neutre.
//!
//! Est une valeur de style écrite en dur, dans le code hors tests :
//!
//! - un appel à une fonction de couleur de GPUI (`rgb(`, `rgba(`, `hsla(`,
//!   `hsl(`, `black(`, `white(`, `red(`, `green(`, `blue(`, `yellow(`,
//!   `transparent_black(`, `transparent_white(`, `opaque_grey(`), quel que
//!   soit son argument, ou son import sous un autre nom (`rgb as …`) ;
//! - une couleur ou une ombre construite à la main (`Hsla {`, `Rgba {`,
//!   `BoxShadow {`), une graisse ou une longueur construite
//!   (`FontWeight(`, `Rems(`, `Pixels(`) ;
//! - une longueur littérale : `px(`, `rems(` ou `relative(` dont l'argument
//!   commence par un nombre (`px(12.)`, `relative(-0.5)`, `px(\n8.)`) ;
//! - `.opacity(` dont l'argument contient un nombre, où qu'il soit
//!   (`.opacity(if x { 0.5 } else { t.opacity.full })`), `.line_height(`
//!   suivi d'un nombre ;
//! - une graisse nommée (`FontWeight::`) ou une police écrite
//!   (`.font_family("…")`) ;
//! - un raccourci de taille de GPUI : marge, espacement, dimension,
//!   position, rayon, bordure, soulignement, taille de texte ou ombre suivie
//!   d'une grandeur (`.p_2()`, `.gap_1p5()`, `.w_8()`, `.top_1()`,
//!   `.text_sm()`, `.rounded_md()`, `.border_1()`, `.text_decoration_1()`,
//!   `.shadow_lg()`…).
//!
//! Est de la mise en page neutre, permise : `flex`, `flex_1`, `flex_col`,
//! l'alignement, le défilement, `absolute`, `relative`, et les raccourcis
//! dont la grandeur est nulle, pleine ou automatique (`w_full`,
//! `size_full`, `h_full`, `min_w_0`, `inset_0`, `top_0`, `w_auto`,
//! `rounded_full` pour un cercle ou une pilule, `shadow_none`), ainsi que
//! les fractions (`w_1_2`) et `relative(1.)` (toute la place).
//!
//! Restent permis, car ils partent du thème ou du modèle : un calcul sur
//! une valeur du thème (`.p(t.space.md * 2.)`, hors `.opacity(`), une
//! longueur nommée (`px(WIDTH)`, la constante dit ce qu'elle mesure) et
//! une longueur calculée (`px(f32::from(…))`, `relative(fraction)`).

pub mod source;

/// Valeur de style trouvée, avec sa ligne.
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

/// Types de style construits à la main par leurs champs.
const STRUCTS: [&str; 3] = ["Hsla", "Rgba", "BoxShadow"];

/// Constructeurs de graisse ou de longueur.
const CONSTRUCTORS: [&str; 3] = ["FontWeight", "Rems", "Pixels"];

/// Fonctions de longueur dont l'argument ne doit pas être un nombre.
const LENGTHS: [&str; 3] = ["px", "rems", "relative"];

/// Préfixes des raccourcis de taille de GPUI (`styled.rs` et
/// `gpui-macros`), du plus long au plus court pour un même début.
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

/// Grandeurs neutres d'un raccourci.
const NEUTRAL: [&str; 4] = ["0", "full", "auto", "none"];

/// Valeurs de style écrites en dur dans `source`.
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

/// Le mot `word`, à `start` dans le code, écrit-il une valeur de style ?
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
        || (method && word == "font_family" && argument.trim_start().starts_with('"'))
        || (method && call && is_size_shortcut(word))
        || (method && is_text_size(word))
}

/// Texte montré pour une valeur trouvée : le mot et le début de ce qui
/// suit, blancs resserrés.
fn shown(word: &str, after: &str) -> String {
    let start: String = after.chars().take(40).collect();
    let tight = start.split_whitespace().collect::<Vec<_>>().join("");
    format!("{word}{}", tight.chars().take(12).collect::<String>())
}

/// Contenu des parenthèses qui ouvrent `after`, retours à la ligne
/// compris ; vide sans parenthèse.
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

/// Un littéral numérique quelque part dans l'argument.
fn has_number(argument: &str) -> bool {
    words(argument).any(|(_, word)| word.starts_with(|c: char| c.is_ascii_digit()))
}

/// `rgb as couleur` : import sous un autre nom, qui échapperait au reste.
fn is_renamed(after: &str) -> bool {
    after
        .strip_prefix("as")
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// `-> Hsla {`, `for Hsla {`, `impl Hsla {` : le type, pas une valeur.
fn is_type_position(before: &str) -> bool {
    before.ends_with("->")
        || words(before).last().is_some_and(|(start, word)| {
            start + word.len() == before.len() && (word == "for" || word == "impl")
        })
}

/// `relative(1.)` : toute la place, comme `w_full` (élément de texte
/// dessiné à la main, `text_input/element.rs`).
fn is_full(word: &str, argument: &str) -> bool {
    word == "relative" && matches!(argument.trim(), "1." | "1.0")
}

/// Tailles de texte nommées (`.text_xs()` à `.text_4xl()`, `.text_base()`).
fn is_text_size(word: &str) -> bool {
    const SIZES: [&str; 8] = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl"];
    word.strip_prefix("text_")
        .is_some_and(|size| SIZES.contains(&size))
}

/// Raccourci de taille avec une grandeur non neutre : un préfixe connu,
/// `_`, puis un nombre (`2`, `1p5`, `neg_1`) ou un nom de taille (`xs` à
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

/// Identifiants et nombres du texte, avec leur position.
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
