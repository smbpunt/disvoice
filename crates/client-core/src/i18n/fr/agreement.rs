//! Ce que la page d'administration demande avant un changement, en français.

use disvoice_protocol::{CleanupCount, Retention};

use crate::i18n::agreement::{AgreementLabel, AgreementText, Shown};
use crate::i18n::{Lang, StorageLabel, cleanup_amount};

pub(crate) fn label(label: AgreementLabel) -> &'static str {
    match label {
        AgreementLabel::AdminsAlone => "Admin seulement",
        AgreementLabel::SomeRole => "un autre rôle",
        AgreementLabel::SomeChannel => "un canal",
        AgreementLabel::Renewed => {
            "Quelque chose a changé depuis : voici ce que cela ferait maintenant."
        }
        AgreementLabel::Move => "Déplacer",
    }
}

pub(crate) fn text(text: &AgreementText) -> String {
    match text {
        AgreementText::Opened(shown) => channels(
            shown,
            "sera visible par plus de monde",
            "seront visibles par plus de monde",
        ),
        AgreementText::Shortened(shown) => channels(
            shown,
            "sera gardé moins longtemps",
            "seront gardés moins longtemps",
        ),
        AgreementText::Closed(shown) => channels(
            shown,
            "ne sera plus visible par certains",
            "ne seront plus visibles par certains",
        ),
        AgreementText::Unknown => "Cette version ne sait pas montrer les conséquences de ce \
             changement. Mettez Disvoice à jour pour le faire."
            .to_owned(),
        AgreementText::DeleteRole(role) => format!("Supprimer le rôle « {role} » ?"),
        AgreementText::Holders(1) => "1 membre perd ce rôle.".to_owned(),
        AgreementText::Holders(count) => format!("{count} membres perdent ce rôle."),
        AgreementText::Today(what) => format!("Aujourd'hui : {what}"),
        AgreementText::Then(what) => format!("Ensuite : {what}"),
        AgreementText::Kept { files, messages } => kept(*files, *messages),
        AgreementText::Leaving(count) if *count == CleanupCount::default() => {
            "Rien n'est à supprimer tout de suite.".to_owned()
        }
        AgreementText::Leaving(count) => {
            let what = cleanup_amount(*count, Lang::Fr);
            format!("Supprimé tout de suite, environ : {what}.")
        }
        AgreementText::More(1) => "et 1 autre canal".to_owned(),
        AgreementText::More(count) => format!("et {count} autres canaux"),
    }
}

fn channels(shown: &Shown, one: &str, several: &str) -> String {
    match shown {
        Shown::One(name) => format!("« {name} » {one}"),
        Shown::Several(count) => format!("{count} canaux {several}"),
    }
}

fn kept(files: Option<Retention>, messages: Option<Retention>) -> String {
    let long = |kept| StorageLabel::Retention(kept).text(Lang::Fr);
    let files = files.map(|kept| format!("fichiers {}", long(kept)));
    let messages = messages.map(|kept| format!("messages {}", long(kept)));
    let parts: Vec<String> = files.into_iter().chain(messages).collect();
    parts.join(", ")
}
