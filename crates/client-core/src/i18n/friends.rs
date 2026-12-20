//! "Amis en ligne" of the home (F372 to F375).

use super::{Lang, en, fr};

/// Label of "Amis en ligne", without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendsLabel {
    /// Title of the section (F372).
    Title,
}

impl FriendsLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::friends::label(self),
            Lang::En => en::friends::label(self),
        }
    }
}

/// Sentence of "Amis en ligne", with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FriendsText {
    /// The voice room a member is in (F374).
    InVoice(String),
    /// Unfolds the rest of a server's members (F375).
    SeeAll(usize),
}

impl FriendsText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::friends::text(self),
            Lang::En => en::friends::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F372, F374, F375: the texts of the specification, word for word,
    /// and their English.
    #[test]
    fn friends_texts_follow_the_specification() {
        assert_eq!(FriendsLabel::Title.text(Lang::Fr), "Amis en ligne");
        assert_eq!(FriendsLabel::Title.text(Lang::En), "Friends online");
        let voice = FriendsText::InVoice("Général".into());
        assert_eq!(voice.text(Lang::Fr), "en vocal dans Général");
        assert_eq!(voice.text(Lang::En), "in voice in Général");
        assert_eq!(FriendsText::SeeAll(14).text(Lang::Fr), "Voir tout (14)");
        assert_eq!(FriendsText::SeeAll(14).text(Lang::En), "See all (14)");
    }
}
