//! Groups, the member picker, "typing…" and "seen" (F318 to F321, F327,
//! F328, F331).

use super::{Lang, en, fr};

/// Label of the groups and of the member picker, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupLabel {
    /// "+" of the section, and title of the picker that opens (F321).
    NewConversation,
    /// Title of the picker that adds to a group (F318).
    AddTitle,
    /// The sentence on encryption, at the top of the picker (F331).
    NotEncrypted,
    /// Placeholder of the search of the picker (F321).
    SearchPlaceholder,
    /// The search found nobody.
    NoMatch,
    /// The search is on its way.
    Searching,
    /// Nobody else online, before any search.
    NobodyOnline,
    /// A tenth member ticked (F318).
    GroupFull,
    /// Validates one member: their direct message.
    Write,
    /// Validates several members: a new group.
    CreateGroup,
    /// Adds the ticked members to the group; button of the header too.
    Add,
    /// Manager: entry of the menu of a participant (F380).
    RemoveFromGroup,
    /// Button of the question before removing a participant (F380).
    Remove,
    /// Manager: renames the group (F318); tooltip of the pencil (F379)
    /// and button of the name window.
    Rename,
    /// Title of the window that renames.
    NameTitle,
    /// Placeholder of the name: empty, the group has none.
    NamePlaceholder,
    /// A name refused.
    NameInvalid,
    /// "Leave the group", and the confirmation's button (F319).
    Leave,
    /// The question before leaving (F319).
    LeaveQuestion,
    /// The confirmation's button.
    LeaveConfirm,
    /// Under the last of my messages the other read (F328).
    Seen,
    /// A manager's action refused to another (F318).
    ManagerOnly,
}

impl GroupLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::groups::label(self),
            Lang::En => en::groups::label(self),
        }
    }
}

/// Sentence of the groups, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupText {
    /// A member was added (F320).
    Joined(String),
    /// A participant left (F320).
    Left(String),
    /// The manager removed a participant (F320).
    Removed(String),
    /// The group has a new name (F320).
    Renamed(String),
    /// The question before removing a participant, by nickname (F380).
    RemoveQuestion(String),
    /// Who writes, the first writer first (F327).
    Typing(Vec<String>),
    /// Who read my message in a group (F328): three nicknames at most,
    /// then how many more.
    SeenBy(Vec<String>, usize),
    /// Before the excerpt of another's last message in a group (F323).
    AuthorPrefix(String),
}

impl GroupText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::groups::text(self),
            Lang::En => en::groups::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// F318, F319, F321, F331: the words of the specification in French,
    /// and an English text.
    #[test]
    fn the_words_of_the_specification_are_kept() {
        let labels = [
            (
                GroupLabel::NotEncrypted,
                "Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque.",
                "Direct messages are not end-to-end encrypted: whoever hosts the server can read them on their disk.",
            ),
            (
                GroupLabel::GroupFull,
                "Un groupe compte 10 participants au plus.",
                "A group has 10 participants at most.",
            ),
            (
                GroupLabel::LeaveQuestion,
                "Quitter ce groupe ?",
                "Leave this group?",
            ),
            (GroupLabel::Seen, "Vu", "Seen"),
            (
                GroupLabel::RemoveFromGroup,
                "Retirer du groupe",
                "Remove from the group",
            ),
            (GroupLabel::Remove, "Retirer", "Remove"),
        ];
        for (label, fr, en) in labels {
            assert_eq!(label.text(Lang::Fr), fr);
            assert_eq!(label.text(Lang::En), en);
        }
    }

    /// F320: the discreet lines.
    #[test]
    fn the_lines_of_a_group_are_translated() {
        let lines = [
            (
                GroupText::Joined("bob".into()),
                "bob a rejoint le groupe.",
                "bob joined the group.",
            ),
            (
                GroupText::Left("bob".into()),
                "bob a quitté le groupe.",
                "bob left the group.",
            ),
            (
                GroupText::Removed("bob".into()),
                "bob a été retiré du groupe.",
                "bob was removed from the group.",
            ),
            (
                GroupText::Renamed("Jeux".into()),
                "Le groupe s'appelle maintenant Jeux.",
                "The group is now called Jeux.",
            ),
            (
                GroupText::RemoveQuestion("bob".into()),
                "Retirer bob du groupe ?",
                "Remove bob from the group?",
            ),
        ];
        for (text, fr, en) in lines {
            assert_eq!(text.text(Lang::Fr), fr);
            assert_eq!(text.text(Lang::En), en);
        }
    }

    /// F327: one, two, then three writers and more.
    #[test]
    fn typing_names_one_two_then_several() {
        let cases = [
            (names(&["bob"]), "bob écrit…", "bob is typing…"),
            (
                names(&["bob", "chloé"]),
                "bob et chloé écrivent…",
                "bob and chloé are typing…",
            ),
            (
                names(&["bob", "chloé", "dan"]),
                "Plusieurs personnes écrivent…",
                "Several people are typing…",
            ),
        ];
        for (writers, fr, en) in cases {
            let text = GroupText::Typing(writers);
            assert_eq!(text.text(Lang::Fr), fr);
            assert_eq!(text.text(Lang::En), en);
        }
    }

    /// F328: three nicknames, then "and {n} others".
    #[test]
    fn seen_by_names_three_then_the_others() {
        let cases = [
            (names(&["bob"]), 0, "Vu par bob", "Seen by bob"),
            (
                names(&["bob", "chloé", "dan"]),
                0,
                "Vu par bob, chloé, dan",
                "Seen by bob, chloé, dan",
            ),
            (
                names(&["bob", "chloé", "dan"]),
                1,
                "Vu par bob, chloé, dan et 1 autre",
                "Seen by bob, chloé, dan and 1 other",
            ),
            (
                names(&["bob", "chloé", "dan"]),
                4,
                "Vu par bob, chloé, dan et 4 autres",
                "Seen by bob, chloé, dan and 4 others",
            ),
        ];
        for (readers, more, fr, en) in cases {
            let text = GroupText::SeenBy(readers, more);
            assert_eq!(text.text(Lang::Fr), fr);
            assert_eq!(text.text(Lang::En), en);
        }
    }
}
