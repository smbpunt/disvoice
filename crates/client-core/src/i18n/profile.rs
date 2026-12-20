//! Profile (F278 to F305): line shown when the server changed my nickname
//! while I was offline, the "Profile" tab of the settings and its refusals.

use disvoice_protocol::LinkSite;

use super::{Lang, en, fr};

/// Label of the "Profile" tab, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileLabel {
    /// Title of the list of connected servers (F304).
    Server,
    /// No server connected: what the page still sets (F304).
    NoServer,
    /// My profile on the chosen server is being read.
    Loading,
    /// Title of the picture part (F297).
    Photo,
    /// Opens the system file picker (F297).
    ChoosePhoto,
    /// The chosen picture is being prepared (F298).
    Preparing,
    /// What the preview shows (F298).
    PreviewHint,
    /// Removes my picture (F302).
    RemovePhoto,
    /// The question before removing a picture (F377).
    RemovePhotoQuestion,
    /// Confirms the removal of a picture (F377).
    Remove,
    /// Title of the nickname part (F278).
    Nickname,
    /// Title of the tagline part (F293).
    Tagline,
    /// What the tagline accepts (F293).
    TaglineHint,
    /// Title of the links part (F294).
    Links,
    /// No link yet.
    NoLinks,
    /// Field of the address or account name (F294).
    LinkField,
    /// Adds the typed link to the list.
    AddLink,
    /// Removes a link from the list.
    RemoveLink,
    /// Saves a part (F305).
    Save,
    /// A part is being saved.
    Saving,
    /// A part was saved, shown two seconds (F376).
    Saved,
    /// Title of the status part (F284).
    Status,
    /// "Go away automatically" (F288).
    AutoAway,
    /// Title of the delays (F288).
    AwayDelay,
    /// No idle source on this system (F292).
    Unavailable,
    /// Title of the identity part (F63).
    Identity,
    /// Reads my profile again after a failed reading.
    Retry,
    /// "Save" of a picture greyed: another one is being sent.
    PhotoBusy,
    /// "Hide profile pictures" is ticked: said in the picture part (F301).
    PhotosHidden,
    /// Address of a site outside the list (F294).
    OtherSite,
    /// A sixth link (F294).
    TooManyLinks,
    /// A link already in the list (F294).
    DuplicateLink,
    /// A GIF chosen as picture (F297).
    GifRefused,
    /// A file above 2 MiB (F297).
    TooHeavy,
    /// Unreadable file, or another type (F297).
    NotAnImage,
    /// Image too large to be decoded by the client.
    TooManyPixels,
    /// The picture could not be encoded again.
    NotPrepared,
    /// Tagline with a forbidden character (F293).
    TaglineInvalid,
    /// Part disabled by the server (F305, F312).
    PartDisabled,
    /// `avatar_too_large`: above 256 KiB for the server (F298).
    AvatarTooLarge,
    /// `not_an_image`: the server erased the upload (F298).
    ServerNotAnImage,
    /// `unknown_upload`: the upload expired after 10 minutes.
    UploadExpired,
    /// `upload_incomplete`.
    UploadIncomplete,
    /// `remove_avatar` without a picture (`not_found`).
    NoPhoto,
    /// Name of a site of the list, the same in every language.
    Site(LinkSite),
}

impl ProfileLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::profile::label(self),
            Lang::En => en::profile::label(self),
        }
    }
}

/// Name of a site of the list (F294): a brand name, never translated.
pub(crate) fn site_name(site: LinkSite) -> &'static str {
    match site {
        LinkSite::Github => "GitHub",
        LinkSite::Gitlab => "GitLab",
        LinkSite::Twitch => "Twitch",
        LinkSite::Youtube => "YouTube",
        LinkSite::X => "X",
        LinkSite::Bluesky => "Bluesky",
        LinkSite::Instagram => "Instagram",
        LinkSite::Tiktok => "TikTok",
        LinkSite::Steam => "Steam",
        LinkSite::Reddit => "Reddit",
        LinkSite::Linkedin => "LinkedIn",
    }
}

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
    /// Invalid account name for this site (F294).
    InvalidHandle(LinkSite),
    /// A part not saved, with the reason (F305).
    NotSaved(String),
    /// A delay of the automatic "Away", in minutes (F288).
    Minutes(u64),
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

    /// F292, F294, F297: the sentences of the specification, word for
    /// word.
    #[test]
    fn page_refusals_follow_the_specification() {
        let cases = [
            (ProfileLabel::OtherSite, "Ce site n'est pas dans la liste."),
            (
                ProfileLabel::GifRefused,
                "Les GIF ne sont pas acceptés comme photo de profil.",
            ),
            (ProfileLabel::TooHeavy, "Image trop lourde (2 Mo au plus)."),
            (
                ProfileLabel::NotAnImage,
                "Ce fichier n'est pas une image PNG, JPEG ou WebP.",
            ),
            (ProfileLabel::Unavailable, "Indisponible sur ce système."),
            (ProfileLabel::AutoAway, "Passer absent automatiquement"),
        ];
        for (label, french) in cases {
            assert_eq!(label.text(Lang::Fr), french);
            assert!(!label.text(Lang::En).is_empty());
        }
        assert_eq!(
            ProfileText::InvalidHandle(LinkSite::Github).text(Lang::Fr),
            "Identifiant invalide pour GitHub."
        );
        assert_eq!(
            ProfileText::InvalidHandle(LinkSite::Github).text(Lang::En),
            "Invalid account name for GitHub."
        );
        assert_eq!(ProfileText::Minutes(15).text(Lang::Fr), "15 minutes");
        assert_eq!(
            ProfileLabel::Site(LinkSite::Tiktok).text(Lang::En),
            "TikTok"
        );
    }
}
