//! Ce qui compte comme texte affichable (F187), et les exemptions, toutes
//! nommées ici. Un littéral est affichable s'il contient une lettre une
//! fois retirés les emplacements de `format!` (et ceux de `chrono` dans
//! un format de date), et qu'il n'est ni une clé, ni un nom de variable
//! d'environnement, ni une adresse web, ni un nom de la liste ci-dessous.
//! En position d'affichage ([`is_shown`]) ou dans un format de date, seule la liste des noms
//! l'exempte : un mot seul en minuscules y est un texte.

use std::path::Path;

use super::position::Call;

/// Attributs dont les chaînes ne s'affichent pas telles quelles :
/// messages `#[error]` (une erreur affichée passe par `ErrorText`, qui
/// reprend ce message en français et a son anglais, F188) et noms de
/// types ou de fonctions `serde`.
pub const ATTRIBUTES: [&str; 2] = ["error", "serde"];

/// Macros des journaux (`tracing`), qui ne sont pas traduits (F189).
pub const MACROS: [&str; 5] = ["trace", "debug", "info", "warn", "error"];

/// Polices nommées par `.font_family(…)`.
const FONTS: [&str; 1] = ["Menlo"];

/// Seul fichier dont le contexte `anyhow` (`.context(…)`) est exempté :
/// erreurs du lancement, écrites sur la sortie d'erreur avant toute
/// fenêtre, comme les journaux (F189).
const LAUNCH: &str = "crates/client/src/main.rs";

/// Méthodes qui reçoivent un format de date `chrono` (`%Y`, `%H`…).
const DATE_FORMATS: [&str; 2] = ["render", "format"];

/// Fonctions de `views/widgets.rs` et `views/controls.rs` dont le premier
/// argument est l'identifiant de l'élément et le deuxième son libellé.
const WIDGETS: [&str; 7] = [
    "button",
    "link",
    "link_on",
    "chip",
    "danger_chip",
    "toggle",
    "tab",
];

/// Noms propres, unités, niveaux du format des journaux et textes jamais
/// affichés, tels quels dans toutes les langues.
pub const NAMES: [&str; 22] = [
    // Nom de l'application et sa licence (F147).
    "Disvoice",
    "AGPL-3.0-or-later",
    // Polices du thème (F159, F192) : celles de l'interface et du code des
    // messages, embarquées, et celle à chasse fixe de chaque système
    // (`theme/metrics.rs`).
    "Geist",
    "Geist Mono",
    "Menlo",
    "Consolas",
    "DejaVu Sans Mono",
    // Systèmes, dans « À propos » (F147).
    "macOS",
    "Windows",
    "Linux",
    // Unités des curseurs et du débit (F20, F23, F26).
    "dB",
    "dBFS",
    "kbit/s",
    // Niveaux lus dans les lignes du fichier des journaux (F64).
    "TRACE",
    "DEBUG",
    "INFO",
    "WARN",
    "ERROR",
    // Contextes clavier de GPUI des champs de saisie (`keys.rs`) : champ
    // sur une ligne, zone d'écriture à plusieurs lignes.
    "TextInput",
    "Multiline",
    "TextInput Multiline",
    // Refus `serde` d'un rectangle de fenêtre enregistré : la lecture
    // tolérante d'`audio.json` l'avale, il n'est jamais affiché.
    "rectangle vide",
];

/// Position d'un littéral, pour la règle d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Position d'affichage ([`is_shown`]).
    Shown,
    /// Format de date `chrono` ([`is_date_format`]).
    DateFormat,
    /// Toute autre position.
    Other,
}

/// Argument exempté par sa position, dans le fichier `file` : contexte
/// clavier de GPUI, nom de police connu, contexte `anyhow` du lancement.
pub fn is_exempt(call: &Call, literal: &str, file: &Path) -> bool {
    call.is_method("key_context")
        || (call.is_method("font_family") && FONTS.contains(&literal))
        || (call.is_method("context") && file.ends_with(LAUNCH))
}

/// Argument d'un appel qui reçoit un format de date `chrono`.
pub fn is_date_format(call: &Call) -> bool {
    call.method && DATE_FORMATS.contains(&call.name.as_str())
}

/// Composants des vues qui affichent leurs premiers arguments, avec leur
/// nombre : titres, légendes, paragraphes, libellés de champs.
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

/// Méthodes qui affichent leur premier argument : texte d'attente d'un
/// champ, titre d'une fenêtre.
const TEXT_METHODS: [&str; 2] = ["set_placeholder", "set_window_title"];

/// Position d'affichage : enfant d'un élément, composant qui affiche du
/// texte, bulle d'aide, libellé d'un widget (son deuxième argument ou
/// au-delà).
pub fn is_shown(call: &Call) -> bool {
    call.is_method("child")
        || TEXT_COMPONENTS
            .iter()
            .any(|(name, count)| call.is_function(name) && call.arg < *count)
        || (call.arg == 0 && TEXT_METHODS.iter().any(|name| call.is_method(name)))
        || call.is_associated("Tooltip", "text")
        || (is_widget(call) && call.arg >= 1)
}

/// `SharedString::from(…)`, appelé à la position `outer`, affiche son
/// argument, sauf quand la chaîne sert d'identifiant : argument de
/// `.id(…)`, de `.group(…)` ou premier argument d'un widget.
pub fn shared_string_is_shown(outer: Option<&Call>) -> bool {
    !outer.is_some_and(|call| {
        call.is_method("id") || call.is_method("group") || (is_widget(call) && call.arg == 0)
    })
}

fn is_widget(call: &Call) -> bool {
    WIDGETS.iter().any(|name| call.is_function(name))
}

/// Le littéral est-il un texte d'interface ? `place` dit où il est.
pub fn is_display_text(literal: &str, place: Place) -> bool {
    let text = without_placeholders(literal, place == Place::DateFormat);
    let text = text.trim();
    let has_letter = text.chars().any(char::is_alphabetic);
    let plain = !is_key(text) && !is_env_var(text) && !is_url(text);
    has_letter && !NAMES.contains(&text) && (place != Place::Other || plain)
}

/// Retire les emplacements `{…}` de `format!`, et les `%x` de `chrono`
/// dans un format de date.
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

/// Clé : minuscules ASCII, chiffres et `-_./`, sans blanc ni accent.
/// C'est la forme des identifiants d'éléments GPUI, des touches, des noms
/// de fichiers et des chemins d'icônes. Un mot affiché seul en minuscules
/// a aussi cette forme : il n'est trouvé qu'en position d'affichage
/// ([`Place::Shown`]).
fn is_key(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_./".contains(c))
}

/// Nom de variable d'environnement : capitales et chiffres, mots reliés
/// par `_` (au moins deux mots, pour ne pas exempter « CANAUX »).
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

/// Adresse web, sans blanc.
fn is_url(text: &str) -> bool {
    (text.starts_with("https://") || text.starts_with("http://"))
        && !text.contains(char::is_whitespace)
}
