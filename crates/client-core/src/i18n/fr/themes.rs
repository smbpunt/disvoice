//! Themes, in French.

use disvoice_theme::{
    ImageProblem, MAX_IMAGE_BYTES, MAX_IMAGE_PIXELS, MAX_THEME_BYTES, Problem, ProblemKind,
    ValueType,
};

use crate::app::{ImportRefusal, MAX_IMPORTED, ThemeFault, ThemeWarningView};
use crate::i18n::themes::{ThemeLabel, ThemeText};

pub(crate) fn label(label: ThemeLabel) -> &'static str {
    match label {
        ThemeLabel::Import => "Importer un thème",
        ThemeLabel::Importing => "Import du thème en cours…",
        ThemeLabel::Replace => "Remplacer",
        ThemeLabel::ImportedTitle => "Thèmes importés",
        ThemeLabel::Unnamed => "Thème importé",
        ThemeLabel::Gone => "Ce thème n'est plus dans le dossier de Disvoice.",
        ThemeLabel::FixedBackdrop => "Fond fixe",
        ThemeLabel::IgnoreServerThemes => "Ignorer les thèmes des serveurs",
        ThemeLabel::Preview => "Aperçu",
        ThemeLabel::SampleTitle => "Bonsoir",
        ThemeLabel::SampleSection => "Canaux",
        ThemeLabel::SampleBody => "Le texte d'un message.",
        ThemeLabel::SampleDetail => "Une date, une légende.",
        ThemeLabel::SampleLink => "Un lien",
        ThemeLabel::SampleButton => "Bouton",
    }
}

pub(crate) fn text(text: ThemeText<'_>) -> String {
    match text {
        ThemeText::AskReplace(name) => format!(
            "Vous avez déjà un thème nommé « {name} ». Le remplacer par celui que vous importez ?"
        ),
        ThemeText::AskRemove(Some(name)) => {
            format!("Retirer « {name} » ? Le fichier que vous aviez importé n'est pas effacé.")
        }
        ThemeText::AskRemove(None) => {
            "Retirer ce thème ? Le fichier que vous aviez importé n'est pas effacé.".to_owned()
        }
        ThemeText::NotRemoved(why) => format!("Ce thème n'a pas pu être retiré : {why}"),
        ThemeText::Imported(Some(name)) => format!("« {name} » est importé et appliqué."),
        ThemeText::Imported(None) => "Le thème est importé et appliqué.".to_owned(),
        ThemeText::HardToRead(count) => {
            let texts = match count {
                1 => "Un texte est difficile".to_owned(),
                count => format!("{count} textes sont difficiles"),
            };
            format!(
                "{texts} à lire. Le thème marche quand même ; pour corriger, changez ces \
                 couleurs dans le fichier et importez-le à nouveau."
            )
        }
        ThemeText::Refused(refusal) => refused(refusal),
        ThemeText::Place(problem) => place(problem),
        ThemeText::Problem(kind) => problem(kind),
        ThemeText::MoreProblems(1) => "Et 1 autre problème.".to_owned(),
        ThemeText::MoreProblems(count) => format!("Et {count} autres problèmes."),
        ThemeText::Warning(warning) => contrast(warning),
        ThemeText::FaultInMenu(fault) => fault_in_menu(fault).to_owned(),
        ThemeText::Fault(fault) => self::fault(fault),
        ThemeText::NotApplied(why) => {
            format!("{why} En attendant, « Système » s'applique ; votre choix est gardé.")
        }
    }
}

fn refused(refusal: &ImportRefusal) -> String {
    let why = match refusal {
        ImportRefusal::Unreadable(why) => {
            format!("Disvoice n'arrive pas à lire ce fichier ({why}).")
        }
        ImportRefusal::NotAFile => "Ce que vous avez choisi n'est pas un fichier.".to_owned(),
        ImportRefusal::Invalid(rejected) => {
            match rejected.problems().len().saturating_add(rejected.more()) {
                1 => "1 problème à corriger dans le fichier.".to_owned(),
                count => format!("{count} problèmes à corriger dans le fichier."),
            }
        }
        ImportRefusal::Full => format!(
            "Vous avez déjà {MAX_IMPORTED} thèmes importés, le maximum. Retirez-en un, puis \
             recommencez."
        ),
        ImportRefusal::NotPrepared => "Disvoice n'a pas réussi à le préparer ; le fichier n'est \
             pas en cause. Réessayez."
            .to_owned(),
        ImportRefusal::NotKept(why) => {
            format!("Disvoice n'a pas pu l'enregistrer sur le disque ({why}).")
        }
    };
    format!("Le thème n'est pas importé, rien n'a changé. {why}")
}

fn place(Problem { line, key, .. }: &Problem) -> String {
    match (line, key.as_str()) {
        (Some(line), "") => format!("Ligne {line}"),
        (Some(line), key) => format!("Ligne {line}, {key}"),
        (None, "") => "Tout le fichier".to_owned(),
        (None, key) => key.to_owned(),
    }
}

const MALFORMED: &str = "Le fichier est mal écrit ici : guillemet, crochet ou accolade \
             oublié, clé écrite deux fois, texte sur plusieurs lignes, ou fichier qui n'est pas \
             enregistré en UTF-8.";

const UNKNOWN_KEY: &str = "Disvoice ne connaît pas cette clé. Vérifiez son orthographe et sa place dans le \
             fichier.";

fn problem(kind: &ProblemKind) -> String {
    match kind {
        ProblemKind::TooHeavy => format!(
            "Le fichier dépasse {} Kio. Retirez des commentaires.",
            MAX_THEME_BYTES / 1024
        ),
        ProblemKind::Malformed => MALFORMED.to_owned(),
        ProblemKind::NewerFormat => "Ce thème a été fait pour une version plus récente de \
             Disvoice. Mettez Disvoice à jour."
            .to_owned(),
        ProblemKind::MissingKey => "Cette clé manque. Ajoutez-la avec sa valeur.".to_owned(),
        ProblemKind::UnknownKey => UNKNOWN_KEY.to_owned(),
        ProblemKind::WrongType { expected } => wrong_type(*expected).to_owned(),
        ProblemKind::BadColor => "Couleur mal écrite. Écrivez-la comme \"#F2D54B\" ou \"#F2D54B \
             72%\", avec une seule espace."
            .to_owned(),
        ProblemKind::NotOpaque => {
            "Cette couleur doit être pleine : retirez le pourcentage.".to_owned()
        }
        ProblemKind::VeilTooLight { min } => {
            format!("Le voile posé sur l'image est trop léger : mettez au moins {min} %.")
        }
        ProblemKind::OutOfRange { min, max } => {
            format!("Ce nombre doit être compris entre {min} et {max}.")
        }
        ProblemKind::WrongCount { min, max } if min == max => format!("Il en faut {max}."),
        ProblemKind::WrongCount { min, max } => format!("Il en faut entre {min} et {max}."),
        ProblemKind::UnknownChoice { choices } => {
            format!("Mot inconnu. Choisissez parmi : {}.", choices.join(", "))
        }
        ProblemKind::StopsOutOfOrder => {
            "Les nombres « at » doivent augmenter d'une couleur à la suivante.".to_owned()
        }
        ProblemKind::NameLength { max } => {
            format!("Le nom du thème doit faire de 1 à {max} caractères.")
        }
        ProblemKind::InvisibleName => "Le nom du thème contient un caractère invisible, ou \
             commence ou finit par une espace."
            .to_owned(),
        ProblemKind::ReservedName => {
            "Ce nom est celui d'un thème de Disvoice. Choisissez-en un autre.".to_owned()
        }
        ProblemKind::BadImageName => "Écrivez seulement le nom du fichier de l'image, sans \
             dossier, sans adresse et sans caractère interdit."
            .to_owned(),
        ProblemKind::Image(image) => self::image(*image),
    }
}

fn wrong_type(expected: ValueType) -> &'static str {
    match expected {
        ValueType::Text => "Il faut un texte, entre guillemets droits.",
        ValueType::Integer => "Il faut un nombre entier, sans guillemets ni virgule.",
        ValueType::Table => "Il faut un groupe de clés, et non une valeur seule.",
        ValueType::Tables => "Il faut une liste de groupes de clés, entre crochets.",
    }
}

fn image(problem: ImageProblem) -> String {
    match problem {
        ImageProblem::Missing => "Image introuvable ou illisible. Posez-la à côté du fichier du \
             thème, sous ce nom exact ; un raccourci vers elle ne suffit pas."
            .to_owned(),
        ImageProblem::NotAnImage => {
            "Ce fichier n'est pas une image PNG, JPEG ou WebP, ou il est abîmé.".to_owned()
        }
        ImageProblem::TooHeavy => {
            format!("Cette image dépasse {} Mio.", MAX_IMAGE_BYTES / 1024 / 1024)
        }
        ImageProblem::TooManyPixels => format!(
            "Cette image dépasse {} millions de pixels.",
            MAX_IMAGE_PIXELS / 1_000_000
        ),
    }
}

fn contrast(warning: &ThemeWarningView) -> String {
    let ground = match warning.ground() {
        Some(key) => format!("sur {key}"),
        None => "sur le noir autour d'une vidéo".to_owned(),
    };
    let (units, tenths) = (warning.tenths / 10, warning.tenths % 10);
    format!("Contraste de {units},{tenths} pour 1 {ground} ; il faut au moins 4,5.")
}

fn fault_in_menu(fault: ThemeFault) -> &'static str {
    match fault {
        ThemeFault::Damaged => "Fichier abîmé",
        ThemeFault::TooHeavy => "Fichier trop lourd",
        ThemeFault::NewerFormat => "Version plus récente",
        ThemeFault::TooMany => "Un thème de trop",
    }
}

fn fault(fault: ThemeFault) -> String {
    match fault {
        ThemeFault::Damaged => "Le fichier gardé par Disvoice est abîmé ou illisible. Importez \
             ce thème à nouveau, ou retirez-le."
            .to_owned(),
        ThemeFault::TooHeavy => "Le fichier gardé par Disvoice est anormalement lourd. Importez \
             ce thème à nouveau, ou retirez-le."
            .to_owned(),
        ThemeFault::NewerFormat => "Ce thème a été importé par une version plus récente de \
             Disvoice. Mettez Disvoice à jour, ou retirez-le."
            .to_owned(),
        ThemeFault::TooMany => format!(
            "Il y a plus de {MAX_IMPORTED} thèmes importés, le maximum. Retirez-en un, puis \
             relancez Disvoice."
        ),
    }
}
