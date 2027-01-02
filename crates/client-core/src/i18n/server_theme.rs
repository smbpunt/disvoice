//! The theme of a server in the admin menu (F506, F507): the "Theme" tab, what
//! it asks, and why the server has not changed its theme, said with what to do.

use disvoice_protocol::{ErrorCode, QuotaScope};

use super::{Lang, TransferWhy};

/// Text of the "Theme" tab, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerThemeLabel {
    /// Tab of the admin menu.
    Tab,
    /// Gives the theme shown.
    Give,
    /// Chooses the file of another theme.
    Replace,
    /// Asks to remove the theme in place.
    Remove,
    /// Gives the theme shown again, after a failure.
    Retry,
    /// The theme is on its way.
    Sending,
    /// The removal is on its way.
    Removing,
    /// Title of the preview of a theme not given yet.
    NewPreview,
    /// The server has no theme.
    NoTheme,
    /// Its theme is not at hand yet.
    Awaited,
    /// This client ignores the themes of the servers.
    Ignored,
}

impl ServerThemeLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Tab, Lang::Fr) => "Thème",
            (Self::Tab, Lang::En) => "Theme",
            (Self::Give, Lang::Fr) => "Donner au serveur",
            (Self::Give, Lang::En) => "Give to the server",
            (Self::Replace, Lang::Fr) => "Remplacer le thème",
            (Self::Replace, Lang::En) => "Replace the theme",
            (Self::Remove, Lang::Fr) => "Retirer le thème",
            (Self::Remove, Lang::En) => "Remove the theme",
            (Self::Retry, Lang::Fr) => "Réessayer",
            (Self::Retry, Lang::En) => "Try again",
            (Self::Sending, Lang::Fr) => "Envoi du thème au serveur…",
            (Self::Sending, Lang::En) => "Sending the theme to the server…",
            (Self::Removing, Lang::Fr) => "Retrait du thème…",
            (Self::Removing, Lang::En) => "Removing the theme…",
            (Self::NewPreview, Lang::Fr) => "Aperçu du nouveau thème",
            (Self::NewPreview, Lang::En) => "Preview of the new theme",
            (Self::NoTheme, Lang::Fr) => "Ce serveur n'a pas de thème : chacun y voit le sien.",
            (Self::NoTheme, Lang::En) => "This server has no theme: everyone sees their own.",
            (Self::Awaited, Lang::Fr) => {
                "Ce serveur a un thème, que Disvoice n'a pas encore reçu ou n'a pas pu lire."
            }
            (Self::Awaited, Lang::En) => {
                "This server has a theme that Disvoice has not received yet, or could not read."
            }
            (Self::Ignored, Lang::Fr) => {
                "Ce serveur a un thème. Vous ne le voyez pas : « Ignorer les thèmes des \
                 serveurs » est coché dans vos réglages."
            }
            (Self::Ignored, Lang::En) => {
                "This server has a theme. You do not see it: “Ignore server themes” is ticked in \
                 your settings."
            }
        }
    }
}

/// Sentence about the theme of a server, with what it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServerThemeText<'a> {
    /// The theme in place.
    Current(&'a str),
    /// Give this one to the server, which has one already or not?
    AskGive { name: &'a str, replaces: bool },
    /// The server took it.
    Given(&'a str),
    /// Tooltip of the trash of the theme in place, named if it is known.
    RemoveHint(Option<&'a str>),
    /// The theme shown was not given.
    NotGiven(&'a TransferWhy),
    /// The theme in place was not removed.
    NotRemoved(&'a TransferWhy),
    /// Nobody knows whether the theme changed.
    Unanswered,
}

impl ServerThemeText<'_> {
    /// Text in the requested language.
    pub(crate) fn text(self, lang: Lang) -> String {
        match lang {
            Lang::Fr => french(self),
            Lang::En => english(self),
        }
    }
}

fn french(text: ServerThemeText<'_>) -> String {
    use ServerThemeText as T;
    match text {
        T::Current(name) => format!("Thème du serveur : « {name} »."),
        T::AskGive { name, replaces } => {
            let place = if replaces {
                " Il remplacera celui en place."
            } else {
                ""
            };
            format!(
                "Donner « {name} » au serveur ? Ses membres le verront tant que ce serveur est à \
                 l'écran.{place}"
            )
        }
        T::Given(name) => format!("« {name} » est maintenant le thème du serveur."),
        T::RemoveHint(Some(name)) => {
            format!("Retirer « {name} » du serveur. Chacun y retrouvera son propre thème.")
        }
        T::RemoveHint(None) => {
            "Retirer le thème du serveur. Chacun y retrouvera son propre thème.".to_owned()
        }
        T::NotGiven(why) => {
            format!(
                "Le thème n'a pas été donné au serveur : {}",
                reason(why, Lang::Fr)
            )
        }
        T::NotRemoved(why) => format!("Le thème n'a pas été retiré : {}", reason(why, Lang::Fr)),
        T::Unanswered => "La connexion a été coupée avant la réponse du serveur : le thème a \
                          peut-être changé. Regardez celui en place avant de réessayer."
            .to_owned(),
    }
}

fn english(text: ServerThemeText<'_>) -> String {
    use ServerThemeText as T;
    match text {
        T::Current(name) => format!("Theme of the server: “{name}”."),
        T::AskGive { name, replaces } => {
            let place = if replaces {
                " It will replace the one in place."
            } else {
                ""
            };
            format!(
                "Give “{name}” to the server? Its members will see it while this server is on \
                 screen.{place}"
            )
        }
        T::Given(name) => format!("“{name}” is now the theme of the server."),
        T::RemoveHint(Some(name)) => {
            format!("Remove “{name}” from the server. Everyone goes back to their own theme there.")
        }
        T::RemoveHint(None) => {
            "Remove the theme of the server. Everyone goes back to their own theme there."
                .to_owned()
        }
        T::NotGiven(why) => {
            format!(
                "The theme was not given to the server: {}",
                reason(why, Lang::En)
            )
        }
        T::NotRemoved(why) => format!("The theme was not removed: {}", reason(why, Lang::En)),
        T::Unanswered => "The connection was cut before the server answered: the theme may have \
                          changed. Look at the one in place before you try again."
            .to_owned(),
    }
}

/// End of the sentence: why, and what to do.
fn reason(why: &TransferWhy, lang: Lang) -> String {
    match why {
        TransferWhy::Refused(code) => {
            refusal(code).map_or_else(|| other(why, lang), |said| said.text(lang).to_owned())
        }
        TransferWhy::Status(404) => EXPIRED.text(lang).to_owned(),
        TransferWhy::Lost | TransferWhy::Network => match lang {
            Lang::Fr => "la connexion au serveur a été coupée. Réessayez une fois reconnecté.",
            Lang::En => "the connection to the server was cut. Try again once reconnected.",
        }
        .to_owned(),
        TransferWhy::Status(_)
        | TransferWhy::Disk
        | TransferWhy::NoFolder
        | TransferWhy::NoFreeName
        | TransferWhy::Changed
        | TransferWhy::Unreadable => other(why, lang),
    }
}

fn other(why: &TransferWhy, lang: Lang) -> String {
    format!("{}.", why.text(lang))
}

/// End of a sentence, in both languages.
struct Said {
    fr: &'static str,
    en: &'static str,
}

impl Said {
    fn text(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => self.fr,
            Lang::En => self.en,
        }
    }
}

const FORBIDDEN: Said = Said {
    fr: "vous n'êtes plus admin de ce serveur.",
    en: "you are no longer an admin of this server.",
};
const NOT_FOUND: Said = Said {
    fr: "ce serveur n'a plus de thème.",
    en: "this server no longer has a theme.",
};
const SERVER_QUOTA: Said = Said {
    fr: "le serveur n'a plus de place pour son image. Si un thème est en place, retirez-le \
         d'abord : son image compte tant qu'elle n'est pas remplacée.",
    en: "the server has no more room for its image. If a theme is in place, remove it first: its \
         image counts until it is replaced.",
};
const MEMBER_QUOTA: Said = Said {
    fr: "son image dépasse votre quota de fichiers sur ce serveur. Si le thème en place vient de \
         vous, retirez-le d'abord : son image compte tant qu'elle n'est pas remplacée.",
    en: "its image exceeds your file quota on this server. If the theme in place comes from you, \
         remove it first: its image counts until it is replaced.",
};
const TOO_LARGE: Said = Said {
    fr: "son image est trop lourde. Choisissez-en une plus simple, puis importez le thème à \
         nouveau.",
    en: "its image is too heavy. Choose a simpler one, then import the theme again.",
};
const INVALID: Said = Said {
    fr: "il a été refusé. Le serveur n'a peut-être pas la même version de Disvoice que vous.",
    en: "the server refused it. It may not run the same version of Disvoice as you.",
};
const DAMAGED: Said = Said {
    fr: "son image est arrivée abîmée. Réessayez : elle sera envoyée à nouveau.",
    en: "its image arrived damaged. Try again: it will be sent again.",
};
const INCOMPLETE: Said = Said {
    fr: "son image n'est pas arrivée entière. Réessayez : elle sera envoyée à nouveau.",
    en: "its image did not arrive whole. Try again: it will be sent again.",
};
const EXPIRED: Said = Said {
    fr: "l'envoi de son image a expiré. Réessayez : elle sera envoyée à nouveau.",
    en: "the upload of its image expired. Try again: it will be sent again.",
};
const TOO_MANY: Said = Said {
    fr: "trop d'envois sont en attente. Réessayez dans un instant.",
    en: "too many uploads are pending. Try again in a moment.",
};

/// Refusals a theme can meet; the others are said as for any transfer.
fn refusal(code: &ErrorCode) -> Option<Said> {
    match code {
        ErrorCode::Forbidden => Some(FORBIDDEN),
        ErrorCode::NotFound => Some(NOT_FOUND),
        ErrorCode::StorageQuotaReached { scope } => Some(match scope {
            QuotaScope::Server | QuotaScope::Unknown => SERVER_QUOTA,
            QuotaScope::Member => MEMBER_QUOTA,
        }),
        ErrorCode::BackgroundTooLarge => Some(TOO_LARGE),
        ErrorCode::InvalidTheme => Some(INVALID),
        ErrorCode::NotAnImage => Some(DAMAGED),
        ErrorCode::UploadIncomplete => Some(INCOMPLETE),
        ErrorCode::UnknownUpload => Some(EXPIRED),
        ErrorCode::TooManyUploads => Some(TOO_MANY),
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::NicknameTaken
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::TotalQuotaLocked
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::DirectUnavailable
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ConversationFull
        | ErrorCode::ConversationLimitReached
        | ErrorCode::BlockLimitReached
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::Internal
        | ErrorCode::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const DOCUMENT: &str = include_str!("../../../../docs/THEMES.md");

    const LABELS: [ServerThemeLabel; 11] = [
        ServerThemeLabel::Tab,
        ServerThemeLabel::Give,
        ServerThemeLabel::Replace,
        ServerThemeLabel::Remove,
        ServerThemeLabel::Retry,
        ServerThemeLabel::Sending,
        ServerThemeLabel::Removing,
        ServerThemeLabel::NewPreview,
        ServerThemeLabel::NoTheme,
        ServerThemeLabel::Awaited,
        ServerThemeLabel::Ignored,
    ];

    /// F506: each text exists in both languages, none twice.
    #[test]
    fn each_label_exists_in_both_languages() {
        let told = LABELS.map(|label| [Lang::Fr, Lang::En].map(|lang| label.text(lang)));
        let all: HashSet<_> = told.iter().flatten().collect();
        assert_eq!(all.len(), 2 * LABELS.len());
    }

    /// F507: each refusal has its own sentence in both languages, without the
    /// name of a code.
    #[test]
    fn each_refusal_has_its_sentence_in_both_languages() {
        let quota = |scope| ErrorCode::StorageQuotaReached { scope };
        let codes = [
            ErrorCode::Forbidden,
            ErrorCode::NotFound,
            quota(QuotaScope::Server),
            quota(QuotaScope::Member),
            ErrorCode::BackgroundTooLarge,
            ErrorCode::InvalidTheme,
            ErrorCode::NotAnImage,
            ErrorCode::UploadIncomplete,
            ErrorCode::UnknownUpload,
            ErrorCode::TooManyUploads,
        ];
        let whys = codes.map(TransferWhy::Refused);
        let whys: Vec<_> = whys.into_iter().chain([TransferWhy::Lost]).collect();
        let mut seen = HashSet::new();
        for why in &whys {
            for lang in [Lang::Fr, Lang::En] {
                for text in [
                    ServerThemeText::NotGiven(why),
                    ServerThemeText::NotRemoved(why),
                ] {
                    let told = text.text(lang);
                    assert!(told.ends_with('.') && !told.contains('_'), "{told}");
                    assert!(!told.contains("  "), "{told}");
                    assert!(seen.insert(told.clone()), "said twice: {told}");
                }
            }
        }
        assert_eq!(seen.len(), whys.len() * 4);
    }

    /// The current image counts until it is replaced: removing it first is
    /// what makes room.
    #[test]
    fn a_reached_quota_says_to_remove_the_theme_in_place_first() {
        for scope in [QuotaScope::Server, QuotaScope::Member] {
            let why = TransferWhy::Refused(ErrorCode::StorageQuotaReached { scope });
            let told = |lang| ServerThemeText::NotGiven(&why).text(lang);
            assert!(told(Lang::Fr).contains("retirez-le d'abord"));
            assert!(told(Lang::En).contains("remove it first"));
        }
    }

    /// F505: the document names the buttons as they are.
    #[test]
    fn the_documentation_names_the_buttons() {
        for label in [
            ServerThemeLabel::Tab,
            ServerThemeLabel::Give,
            ServerThemeLabel::Replace,
            ServerThemeLabel::Remove,
        ] {
            let quoted = format!("« {} »", label.text(Lang::Fr));
            assert!(DOCUMENT.contains(&quoted), "not in THEMES.md: {quoted}");
        }
    }
}
