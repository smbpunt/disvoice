//! Profile (F278 to F283): line shown when the server changed my
//! nickname while I was offline, and nickname refused.

use super::{Lang, en, fr};

/// Sentence of the profile, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileText {
    /// Neutral line, once, when the nickname given by `welcome` differs
    /// from the one the client kept (F283).
    NicknameNow {
        /// Server name.
        server: String,
        /// Nickname given by the server.
        nickname: String,
    },
    /// Nickname already tied to another identity (F278).
    NicknameTaken,
    /// Change of nickname refused, with the reason.
    NicknameFailed(String),
}

impl ProfileText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::profile::text(self),
            Lang::En => en::profile::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The profile texts exist in both languages.
    #[test]
    fn profile_texts_are_translated() {
        let now = ProfileText::NicknameNow {
            server: "Chez nous".into(),
            nickname: "Bobby".into(),
        };
        assert_eq!(
            now.text(Lang::Fr),
            "Votre pseudo sur Chez nous est maintenant Bobby."
        );
        assert_eq!(
            now.text(Lang::En),
            "Your nickname on Chez nous is now Bobby."
        );
        assert_eq!(
            ProfileText::NicknameTaken.text(Lang::Fr),
            "Ce pseudo est déjà pris sur ce serveur."
        );
        assert_eq!(
            ProfileText::NicknameTaken.text(Lang::En),
            "This nickname is already taken on this server."
        );
        let failed = ProfileText::NicknameFailed("connexion perdue".into());
        assert_eq!(
            failed.text(Lang::Fr),
            "Pseudo non changé : connexion perdue"
        );
    }
}
