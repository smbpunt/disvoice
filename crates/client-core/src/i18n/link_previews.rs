//! Link previews (F384 to F396), in French and in English: the box of the
//! "Appearance" tab, the label of a video card, the warning before
//! opening a link, which is the one of the profile links (F295, F387), and
//! the entry that removes a preview (F394), and the "Link previews" tab of
//! the admin menu (F398 to F400).

use disvoice_protocol::MAX_PREVIEW_DOMAINS;

use super::{Lang, MemberCardLabel};

/// Text of the link previews, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPreviewLabel {
    /// Box of the "Appearance" tab (F396).
    Hide,
    /// Name shown on the card of a video (F385).
    YouTube,
    /// Question of the warning (F387).
    OpenQuestion,
    /// Button of the warning that opens the link.
    Open,
    /// Entry of the menu of a message that removes its preview (F394).
    Remove,
    /// Its tooltip: what goes, and what stays.
    RemoveHint,
    /// Tab of the admin menu (F399).
    Tab,
    /// The previews are enabled on the server.
    Enabled,
    /// The previews are disabled on the server.
    Disabled,
    /// Enables them.
    Enable,
    /// Disables them.
    Disable,
    /// What the server contacts, said in the tab (F400).
    Contacts,
    /// The settings are not read yet.
    Reading,
    /// Title of the allowed list.
    Allowed,
    /// What the allowed list does.
    AllowedHint,
    /// Title of the blocked list.
    Blocked,
    /// What the blocked list does.
    BlockedHint,
    /// An empty list.
    NoDomain,
    /// Adds the domain typed.
    Add,
    /// Removes a domain of a list.
    RemoveDomain,
    /// An entry that is not a domain (F398).
    InvalidDomain,
    /// A domain already in the list.
    Duplicate,
}

impl LinkPreviewLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => french(self),
            Lang::En => english(self),
        }
    }
}

fn french(label: LinkPreviewLabel) -> &'static str {
    use LinkPreviewLabel as L;
    match label {
        L::Hide => "Masquer les aperçus de liens",
        L::YouTube => "YouTube",
        L::OpenQuestion => MemberCardLabel::OpenLinkQuestion.text(Lang::Fr),
        L::Open => MemberCardLabel::Open.text(Lang::Fr),
        L::Remove => "Retirer l'aperçu",
        L::RemoveHint => "Retirer l'aperçu pour tout le monde ; le message reste",
        L::Tab => "Aperçus de liens",
        L::Enabled => "Aperçus de liens activés",
        L::Disabled => "Aperçus de liens désactivés",
        L::Enable => "Activer",
        L::Disable => "Désactiver",
        L::Contacts => {
            "Quand les aperçus sont activés, le serveur contacte les sites cités dans les \
             messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais \
             celle des membres. Le serveur, ou le programme de musique qui lui est relié, \
             contacte aussi YouTube quand une musique ou une vidéo est cherchée ou lancée, même \
             si les aperçus sont désactivés ou YouTube bloqué pour eux."
        }
        L::Reading => "Lecture des réglages…",
        L::Allowed => "Domaines autorisés",
        L::AllowedHint => {
            "Vide : tous les domaines. Sinon, seuls les liens de ces domaines et de leurs \
             sous-domaines ont un aperçu."
        }
        L::Blocked => "Domaines interdits",
        L::BlockedHint => {
            "Les liens de ces domaines et de leurs sous-domaines n'ont jamais d'aperçu."
        }
        L::NoDomain => "Aucun domaine.",
        L::Add => "Ajouter",
        L::RemoveDomain => "Retirer le domaine de la liste",
        L::InvalidDomain => "Domaine invalide.",
        L::Duplicate => "Ce domaine est déjà dans la liste.",
    }
}

fn english(label: LinkPreviewLabel) -> &'static str {
    use LinkPreviewLabel as L;
    match label {
        L::Hide => "Hide link previews",
        L::YouTube => "YouTube",
        L::OpenQuestion => MemberCardLabel::OpenLinkQuestion.text(Lang::En),
        L::Open => MemberCardLabel::Open.text(Lang::En),
        L::Remove => "Remove the preview",
        L::RemoveHint => "Remove the preview for everyone; the message stays",
        L::Tab => "Link previews",
        L::Enabled => "Link previews enabled",
        L::Disabled => "Link previews disabled",
        L::Enable => "Enable",
        L::Disable => "Disable",
        L::Contacts => {
            "When previews are enabled, the server contacts the sites quoted in the \
             messages, direct messages included. These sites see the address of the server, \
             never that of the members. The server, or the music program connected to it, \
             also contacts YouTube when music or a video is searched for or launched, even if \
             previews are disabled or YouTube is blocked for them."
        }
        L::Reading => "Reading the settings…",
        L::Allowed => "Allowed domains",
        L::AllowedHint => {
            "Empty: every domain. Otherwise, only the links of these domains and of their \
             subdomains have a preview."
        }
        L::Blocked => "Blocked domains",
        L::BlockedHint => {
            "The links of these domains and of their subdomains never have a preview."
        }
        L::NoDomain => "No domain.",
        L::Add => "Add",
        L::RemoveDomain => "Remove the domain from the list",
        L::InvalidDomain => "Invalid domain.",
        L::Duplicate => "This domain is already in the list.",
    }
}

/// Text of the admin tab with a parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkPreviewText {
    /// The settings could not be read, and why.
    ReadFailed(String),
    /// A change of the settings refused, and why.
    SetFailed(String),
    /// Domains of a list, out of the most it may hold.
    Count(usize),
    /// The list holds the most domains it may.
    Full,
}

impl LinkPreviewText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match (self, lang) {
            (Self::ReadFailed(why), Lang::Fr) => format!("Réglages des aperçus non lus : {why}"),
            (Self::ReadFailed(why), Lang::En) => format!("Preview settings not read: {why}"),
            (Self::SetFailed(why), Lang::Fr) => format!("Réglage des aperçus refusé : {why}"),
            (Self::SetFailed(why), Lang::En) => format!("Preview setting refused: {why}"),
            (Self::Count(count), Lang::Fr) => format!("{count} sur {MAX_PREVIEW_DOMAINS}"),
            (Self::Count(count), Lang::En) => format!("{count} of {MAX_PREVIEW_DOMAINS}"),
            (Self::Full, Lang::Fr) => {
                format!("Liste pleine : {MAX_PREVIEW_DOMAINS} domaines au plus par liste.")
            }
            (Self::Full, Lang::En) => {
                format!("List full: {MAX_PREVIEW_DOMAINS} domains at most per list.")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_is_the_one_of_the_profile_links() {
        assert_eq!(
            LinkPreviewLabel::OpenQuestion.text(Lang::Fr),
            "Ouvrir ce lien dans votre navigateur ?"
        );
        assert_eq!(
            LinkPreviewLabel::OpenQuestion.text(Lang::En),
            "Open this link in your browser?"
        );
        assert_eq!(LinkPreviewLabel::Open.text(Lang::Fr), "Ouvrir");
        assert_eq!(
            LinkPreviewLabel::Hide.text(Lang::Fr),
            "Masquer les aperçus de liens"
        );
        assert_eq!(LinkPreviewLabel::Hide.text(Lang::En), "Hide link previews");
    }

    #[test]
    fn the_admin_tab_says_what_the_server_contacts() {
        assert_eq!(
            LinkPreviewLabel::Contacts.text(Lang::Fr),
            "Quand les aperçus sont activés, le serveur contacte les sites cités dans les \
             messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais \
             celle des membres. Le serveur, ou le programme de musique qui lui est relié, \
             contacte aussi YouTube quand une musique ou une vidéo est cherchée ou lancée, même \
             si les aperçus sont désactivés ou YouTube bloqué pour eux."
        );
        assert!(
            LinkPreviewLabel::Contacts
                .text(Lang::En)
                .contains("never that of the members")
        );
        assert!(
            LinkPreviewLabel::Contacts.text(Lang::En).contains(
                "also contacts YouTube when music or a video is searched for or launched"
            )
        );
        assert_eq!(LinkPreviewLabel::Tab.text(Lang::Fr), "Aperçus de liens");
        assert_eq!(
            LinkPreviewLabel::InvalidDomain.text(Lang::Fr),
            "Domaine invalide."
        );
        assert_eq!(
            LinkPreviewLabel::InvalidDomain.text(Lang::En),
            "Invalid domain."
        );
        assert_eq!(LinkPreviewText::Count(3).text(Lang::Fr), "3 sur 100");
    }

    #[test]
    fn the_removal_speaks_both_languages() {
        assert_eq!(LinkPreviewLabel::Remove.text(Lang::Fr), "Retirer l'aperçu");
        assert_eq!(
            LinkPreviewLabel::Remove.text(Lang::En),
            "Remove the preview"
        );
    }
}
