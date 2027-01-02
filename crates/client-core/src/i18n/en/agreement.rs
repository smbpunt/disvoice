//! What the administration page asks before a change, in English.

use disvoice_protocol::{CleanupCount, Retention};

use crate::i18n::agreement::{AgreementLabel, AgreementText, Shown};
use crate::i18n::{Lang, StorageLabel, cleanup_amount};

pub(crate) fn label(label: AgreementLabel) -> &'static str {
    match label {
        AgreementLabel::AdminsAlone => "Admins only",
        AgreementLabel::SomeRole => "another role",
        AgreementLabel::SomeChannel => "a channel",
        AgreementLabel::Renewed => "Something changed since: here is what it would do now.",
        AgreementLabel::Move => "Move",
    }
}

pub(crate) fn text(text: &AgreementText) -> String {
    match text {
        AgreementText::Opened(shown) => channels(shown, "will be visible to more people"),
        AgreementText::Shortened(shown) => channels(shown, "will be kept for less time"),
        AgreementText::Closed(shown) => channels(shown, "will no longer be visible to some"),
        AgreementText::Unknown => "This version cannot show the consequences of this change. \
             Update Disvoice to make it."
            .to_owned(),
        AgreementText::DeleteRole(role) => format!("Delete the role “{role}”?"),
        AgreementText::Holders(1) => "1 member loses this role.".to_owned(),
        AgreementText::Holders(count) => format!("{count} members lose this role."),
        AgreementText::Today(what) => format!("Today: {what}"),
        AgreementText::Then(what) => format!("Then: {what}"),
        AgreementText::Kept { files, messages } => kept(*files, *messages),
        AgreementText::Leaving(count) if *count == CleanupCount::default() => {
            "Nothing has to be deleted at once.".to_owned()
        }
        AgreementText::Leaving(count) => {
            let what = cleanup_amount(*count, Lang::En);
            format!("Deleted at once, about: {what}.")
        }
        AgreementText::More(1) => "and 1 other channel".to_owned(),
        AgreementText::More(count) => format!("and {count} other channels"),
    }
}

fn channels(shown: &Shown, what: &str) -> String {
    match shown {
        Shown::One(name) => format!("“{name}” {what}"),
        Shown::Several(count) => format!("{count} channels {what}"),
    }
}

fn kept(files: Option<Retention>, messages: Option<Retention>) -> String {
    let long = |kept| StorageLabel::Retention(kept).text(Lang::En);
    let files = files.map(|kept| format!("files {}", long(kept)));
    let messages = messages.map(|kept| format!("messages {}", long(kept)));
    let parts: Vec<String> = files.into_iter().chain(messages).collect();
    parts.join(", ")
}
