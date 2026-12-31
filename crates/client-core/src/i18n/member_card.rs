//! Card of a member (F306 to F311): its labels, its sentences and the
//! names of the link sites (F294, F295).

use disvoice_protocol::LinkSite;

use crate::state::Role;

use super::{Lang, en, fr};

/// Label of the card, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberCardLabel {
    /// Status of a member not seen connected (F309).
    Offline,
    /// Profile asked, not yet received.
    Loading,
    /// Tooltip of the cross.
    Close,
    /// "Edit my profile", on my own card (F310).
    EditMine,
    /// Title of the admin actions.
    AdminTitle,
    /// Admin: tooltip of the pencil of the nickname (F283).
    Rename,
    /// Admin: clear the tagline (F296).
    ClearTagline,
    /// Tooltip of the icon that kicks: what it does, and that it can be undone.
    KickHint,
    /// Admin: remove a link (F296).
    RemoveLink,
    /// Admin: names the picture, beside its trash (F302).
    Photo,
    /// Admin: remove the picture (F302).
    RemoveAvatar,
    /// Warning before a link (F295).
    OpenLinkQuestion,
    /// Button of the warning that opens the link.
    Open,
    /// Name of a role (F307).
    Role(Role),
    /// Name of a link site.
    Site(LinkSite),
    /// `chrono` pattern of the date of "Member since".
    DatePattern,
}

impl MemberCardLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::member_card::label(self),
            Lang::En => en::member_card::label(self),
        }
    }
}

/// What an admin removes from a profile, to explain a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardRemoval {
    /// The tagline (F296).
    Tagline,
    /// A link (F296).
    Link,
    /// The picture (F302).
    Avatar,
}

/// Sentence of the card, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberCardText {
    /// First connection to the server, as a date (F307).
    MemberSince(String),
    /// Messages still on the server (F307).
    Messages(u64),
    /// Profile not received, with the reason.
    Unavailable(String),
    /// Ban to confirm: the member and the duration chosen.
    ConfirmBan {
        /// Nickname of the member.
        nickname: String,
        /// Duration, as its button says it.
        duration: String,
    },
    /// Removal refused by the server, with the reason.
    Failed {
        /// What was removed.
        removal: CardRemoval,
        /// Reason.
        reason: String,
    },
}

impl MemberCardText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::member_card::text(self),
            Lang::En => en::member_card::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F307, F309, F295: the sentences of the specification, in both
    /// languages; one message is singular.
    #[test]
    fn card_texts_are_translated() {
        let since = MemberCardText::MemberSince("02/03/2026".into());
        assert_eq!(since.text(Lang::Fr), "Membre depuis le 02/03/2026");
        assert_eq!(since.text(Lang::En), "Member since 02/03/2026");
        assert_eq!(MemberCardText::Messages(1).text(Lang::Fr), "1 message");
        assert_eq!(MemberCardText::Messages(12).text(Lang::Fr), "12 messages");
        assert_eq!(MemberCardText::Messages(1).text(Lang::En), "1 message");
        assert_eq!(MemberCardText::Messages(0).text(Lang::En), "0 messages");
        assert_eq!(MemberCardLabel::Offline.text(Lang::Fr), "Hors ligne");
        assert_eq!(MemberCardLabel::Offline.text(Lang::En), "Offline");
        assert_eq!(
            MemberCardLabel::OpenLinkQuestion.text(Lang::Fr),
            "Ouvrir ce lien dans votre navigateur ?"
        );
        assert_eq!(MemberCardLabel::Open.text(Lang::Fr), "Ouvrir");
        assert_eq!(MemberCardLabel::Role(Role::Member).text(Lang::Fr), "Membre");
        assert_eq!(MemberCardLabel::Role(Role::Admin).text(Lang::En), "Admin");
        assert_eq!(
            MemberCardLabel::EditMine.text(Lang::Fr),
            "Modifier mon profil"
        );
        let failed = MemberCardText::Failed {
            removal: CardRemoval::Link,
            reason: "refusé".into(),
        };
        assert_eq!(failed.text(Lang::Fr), "Lien non retiré : refusé");
    }
}
