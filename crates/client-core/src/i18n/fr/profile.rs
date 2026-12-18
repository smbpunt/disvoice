//! Profile, in French.

use crate::i18n::profile::ProfileText;

pub(crate) fn text(text: &ProfileText) -> String {
    match text {
        ProfileText::NicknameNow { server, nickname } => {
            format!("Votre pseudo sur {server} est maintenant {nickname}.")
        }
        ProfileText::NicknameTaken => "Ce pseudo est déjà pris sur ce serveur.".to_owned(),
        ProfileText::NicknameFailed(reason) => format!("Pseudo non changé : {reason}"),
    }
}
