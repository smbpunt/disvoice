//! Langue affichée et catalogues : résolution de la langue du système,
//! choix de l'utilisateur, codes du serveur, pluriels, dates et nombres
//! rendus dans les deux langues (F186, F188).

use super::{Lang, LanguageChoice};

/// F186 : toute variante du français donne le français, quelle que soit
/// la forme (BCP 47 ou POSIX) ; tout le reste, chaîne vide comprise,
/// donne l'anglais.
#[test]
fn the_system_language_is_french_or_english() {
    for locale in ["fr", "fr-FR", "fr-CA", "fr_CA.UTF-8", "FR-be", "fr@euro"] {
        assert_eq!(Lang::from_locale(locale), Lang::Fr, "{locale}");
    }
    for locale in ["en-US", "de-DE", "", "C", "POSIX", "french", "frr-DE"] {
        assert_eq!(Lang::from_locale(locale), Lang::En, "{locale}");
    }
}

/// F186 : « Système » suit la langue du système ; un choix l'emporte.
#[test]
fn the_choice_wins_over_the_system() {
    assert_eq!(LanguageChoice::default(), LanguageChoice::System);
    assert_eq!(LanguageChoice::System.resolve(Lang::En), Lang::En);
    assert_eq!(LanguageChoice::System.resolve(Lang::Fr), Lang::Fr);
    assert_eq!(LanguageChoice::Fr.resolve(Lang::En), Lang::Fr);
    assert_eq!(LanguageChoice::En.resolve(Lang::Fr), Lang::En);
}

#[cfg(feature = "share")]
mod rendered {
    use disvoice_protocol::{ErrorCode, Timestamp};

    use super::super::{ConnectionText, ServersText};
    use super::Lang;
    use crate::app::TimeZoneChoice;
    use crate::servers::RetryCause;

    /// F188 : un code du serveur est traduit par le client.
    #[test]
    fn a_server_code_is_translated() {
        let zone = TimeZoneChoice::Fixed(0);
        let forbidden = ConnectionText::Refusal(ErrorCode::Forbidden, zone);
        assert_eq!(forbidden.text(Lang::Fr), "Vous n'avez pas ce droit");
        assert_eq!(forbidden.text(Lang::En), "You do not have this right");
        let full = ConnectionText::Retry(RetryCause::ServerFull);
        assert_eq!(full.text(Lang::Fr), "serveur plein");
        assert_eq!(full.text(Lang::En), "server full");
    }

    /// F188 : le pluriel suit la langue ; le français garde son texte.
    #[test]
    fn plurals_follow_the_language() {
        let one = ServersText::Unreachable(1);
        let two = ServersText::Unreachable(2);
        assert_eq!(one.text(Lang::Fr), "1 serveur(s) injoignable(s)");
        assert_eq!(two.text(Lang::Fr), "2 serveur(s) injoignable(s)");
        assert_eq!(one.text(Lang::En), "1 server unreachable");
        assert_eq!(two.text(Lang::En), "2 servers unreachable");
    }

    /// F188 : dates et heures selon la langue, « 21:40 » ou « 9:40 PM ».
    #[test]
    fn dates_and_times_follow_the_language() {
        // 27/11/2026 21:40 UTC.
        let evening = Timestamp(1_795_815_600_000);
        let zone = TimeZoneChoice::Fixed(0);
        assert_eq!(zone.format_in(evening, Lang::Fr), "27/11/2026 21:40");
        assert_eq!(zone.format_in(evening, Lang::En), "11/27/2026 9:40 PM");
    }

    /// F188 : une erreur du client est traduite ; en français, c'est son
    /// message des journaux.
    #[test]
    fn a_client_error_is_translated() {
        use crate::identity::IdentityError;
        let error = IdentityError::Invalid("champ manquant".into());
        let text = super::super::ErrorText::Identity(&error);
        assert_eq!(text.text(Lang::Fr), error.to_string());
        assert_eq!(text.text(Lang::En), "invalid identity file: champ manquant");
    }

    /// F188 : les nombres aussi, « 42 % » ou « 42% ».
    #[test]
    fn percentages_follow_the_language() {
        assert_eq!(super::super::percent(Lang::Fr, 42.0), "42 %");
        assert_eq!(super::super::percent(Lang::En, 42.0), "42%");
    }
}

/// F188 : chaque erreur du client montrée à l'utilisateur a son anglais ;
/// en français, c'est son message des journaux.
#[cfg(feature = "share")]
mod errors {
    use super::super::{ErrorText, Translated};
    use super::Lang;
    use crate::app::{AudioPrefsError, InterfacePrefsError};
    use crate::audio::{AudioError, BoundedSetting};
    use crate::connection::ConnectionError;
    use crate::media::MediaError;
    use crate::server_list::ServerListError;
    use crate::voice::VoiceError;

    /// Texte anglais, après avoir vérifié le français.
    fn english(text: ErrorText<'_>, french: String) -> String {
        assert_eq!(text.text(Lang::Fr), french);
        text.text(Lang::En)
    }

    #[test]
    fn audio_settings_errors_are_translated() {
        let error = AudioPrefsError::Invalid("champ manquant".into());
        let text = english(ErrorText::AudioPrefs(&error), error.to_string());
        assert_eq!(text, "invalid audio settings: champ manquant");
    }

    #[test]
    fn interface_settings_errors_are_translated() {
        let error = InterfacePrefsError::Io(std::io::Error::other("disque plein"));
        let text = english(ErrorText::InterfacePrefs(&error), error.to_string());
        assert_eq!(text, "interface settings file: disque plein");
    }

    #[test]
    fn library_errors_are_translated() {
        use crate::app::LibraryError;
        let error = LibraryError::Io(std::io::Error::other("disque plein"));
        let text = english(ErrorText::Library(&error), error.to_string());
        assert_eq!(text, "server arrangement file: disque plein");
        let error = LibraryError::Version(2);
        let text = english(ErrorText::Library(&error), error.to_string());
        assert_eq!(text, "invalid server arrangement: unknown version 2");
    }

    #[test]
    fn server_list_errors_are_translated() {
        let error = ServerListError::Invalid("champ manquant".into());
        let text = english(ErrorText::ServerList(&error), error.to_string());
        assert_eq!(text, "invalid server list: champ manquant");
    }

    #[test]
    fn sharing_errors_are_translated() {
        let error = MediaError::AlreadySharing;
        let text = english(ErrorText::Media(&error), error.to_string());
        assert_eq!(text, "a share is already running");
        let lost = MediaError::Transport(VoiceError::Connection(ConnectionError::Closed));
        let text = english(ErrorText::Media(&lost), lost.to_string());
        assert_eq!(text, "connection closed");
    }

    /// F449: denied, taken and unplugged each say what they are.
    #[test]
    fn each_camera_failure_has_its_own_message() {
        use crate::media::CameraError::{Busy, Denied, Gone};
        let texts =
            |lang| [Denied, Busy, Gone].map(|error| ErrorText::Media(&error.into()).text(lang));
        assert_eq!(
            texts(Lang::Fr),
            [
                "l'accès à la caméra est refusé dans les réglages du système",
                "elle est déjà prise par une autre application",
                "elle n'est plus branchée",
            ]
        );
        assert_eq!(
            texts(Lang::En),
            [
                "access to the camera is denied in the system settings",
                "another application is already using it",
                "it is no longer plugged in",
            ]
        );
    }

    /// Le réglage hors bornes est nommé dans la langue affichée.
    #[test]
    fn out_of_range_settings_are_named() {
        let error = AudioError::OutOfRange(BoundedSetting::MicGain);
        let text = english(ErrorText::Audio(&error), error.to_string());
        assert_eq!(text, "value out of range: mic gain");
        assert_eq!(error.to_string(), "valeur hors bornes : gain du micro");
    }

    /// Message gardé pour le bandeau : la langue se choisit à l'affichage.
    #[test]
    fn a_kept_message_is_shown_in_the_displayed_language() {
        let error = AudioError::Stopped;
        let kept = Translated::new(|lang| ErrorText::Audio(&error).text(lang));
        assert_eq!(kept.text(Lang::Fr), "moteur audio arrêté");
        assert_eq!(kept.text(Lang::En), "audio engine stopped");
    }
}

/// F188 : un refus d'administration nomme la requête dans la langue
/// affichée ; une adresse inutilisable dit pourquoi.
#[cfg(feature = "share")]
mod named {
    use super::super::{AdminAction, AdminText, ConnectionText};
    use super::Lang;
    use crate::app::TimeZoneChoice;
    use crate::servers::{StopReason, UnusableAddress};

    #[test]
    fn a_refused_admin_request_is_named() {
        let failed = AdminText::Failed {
            action: AdminAction::ServerMute,
            reason: "You do not have this right".into(),
        };
        assert_eq!(
            failed.text(Lang::En),
            "Mute mic: You do not have this right"
        );
        let failed = AdminText::Failed {
            action: AdminAction::ServerMute,
            reason: "Vous n'avez pas ce droit".into(),
        };
        assert_eq!(
            failed.text(Lang::Fr),
            "Coupure du micro : Vous n'avez pas ce droit"
        );
    }

    #[test]
    fn an_unusable_address_is_explained() {
        let zone = TimeZoneChoice::Fixed(0);
        let missing = StopReason::Unusable(UnusableAddress::MissingCertificate);
        let text = ConnectionText::Stopped(missing, zone);
        assert_eq!(
            text.text(Lang::Fr),
            "Adresse inutilisable : le serveur n'a présenté aucun certificat"
        );
        assert_eq!(
            text.text(Lang::En),
            "Unusable address: the server presented no certificate"
        );
        let host = StopReason::Unusable(UnusableAddress::InvalidHost("a b".into()));
        let text = ConnectionText::Stopped(host, zone);
        assert_eq!(
            text.text(Lang::En),
            "Unusable address: invalid host name: a b"
        );
    }
}

/// F187 : un même mot commun a une seule traduction, où qu'il s'affiche.
#[test]
fn common_words_are_translated_once() {
    use super::CommonLabel;
    assert_eq!(CommonLabel::Cancel.text(Lang::Fr), "Annuler");
    assert_eq!(CommonLabel::Cancel.text(Lang::En), "Cancel");
    assert_eq!(CommonLabel::Edit.text(Lang::Fr), "Modifier");
    assert_eq!(CommonLabel::Edit.text(Lang::En), "Edit");
}

/// R2, R3, R4 : les infobulles des boutons sans action le disent, et
/// « Retirer ce serveur » du menu reprend le texte de l'écran hors ligne,
/// dans les deux langues. Le menu du serveur n'existe qu'avec le modèle.
#[cfg(feature = "share")]
#[test]
fn buttons_without_action_say_so() {
    use super::{CommonLabel, ServersLabel};
    use crate::app::ServerMenuItem;
    assert_eq!(
        CommonLabel::MoreOptionsSoon.text(Lang::Fr),
        "Plus d'options (bientôt)"
    );
    assert_eq!(
        CommonLabel::MoreOptionsSoon.text(Lang::En),
        "More options (coming soon)"
    );
    assert_eq!(
        CommonLabel::ProfileSoon.text(Lang::Fr),
        "Votre profil (bientôt)"
    );
    assert_eq!(
        CommonLabel::ProfileSoon.text(Lang::En),
        "Your profile (coming soon)"
    );
    for lang in [Lang::Fr, Lang::En] {
        assert_eq!(
            ServersLabel::MenuItem(ServerMenuItem::Remove).text(lang),
            ServersLabel::RemoveThisServer.text(lang)
        );
    }
}

/// F187 : les textes des vues, paramétrés, dans les deux langues.
#[cfg(feature = "share")]
mod views {
    use super::super::{
        AdminText, ChatText, IdentityLabel, IdentityText, ServersText, SettingsText,
    };
    use super::Lang;

    #[test]
    fn view_texts_take_their_parameters_in_both_languages() {
        let title = AdminText::Title("Repaire".into());
        assert_eq!(title.text(Lang::Fr), "Administration — Repaire");
        assert_eq!(title.text(Lang::En), "Administration — Repaire");
        let ban = AdminText::BanWho("bob".into());
        assert_eq!(ban.text(Lang::Fr), "Bannir bob :");
        assert_eq!(ban.text(Lang::En), "Ban bob:");
        let start = ChatText::ChannelStart("général".into());
        assert_eq!(start.text(Lang::Fr), "Début du canal général");
        assert_eq!(start.text(Lang::En), "Start of channel général");
        let key = SettingsText::PushToTalkKey("F13".into());
        assert_eq!(key.text(Lang::Fr), "Touche : F13");
        assert_eq!(key.text(Lang::En), "Key: F13");
        let public = IdentityText::PublicKey("ab12".into());
        assert_eq!(public.text(Lang::Fr), "CLÉ PUBLIQUE : ab12");
        assert_eq!(public.text(Lang::En), "PUBLIC KEY: ab12");
    }

    /// F187 : l'écran listé sous Windows est nommé par le client, dans la
    /// langue affichée, à partir des données du système.
    #[test]
    fn a_listed_screen_is_named_in_both_languages() {
        use super::super::ShareText;
        use crate::media::ScreenName;
        let primary = ScreenName {
            rank: 1,
            primary: true,
            width: 2560,
            height: 1440,
        };
        let other = ScreenName {
            rank: 2,
            primary: false,
            ..primary
        };
        let fr = |screen| ShareText::Screen(screen).text(Lang::Fr);
        let en = |screen| ShareText::Screen(screen).text(Lang::En);
        assert_eq!(fr(primary), "Écran 1 (principal) — 2560 × 1440");
        assert_eq!(fr(other), "Écran 2 — 2560 × 1440");
        assert_eq!(en(primary), "Screen 1 (primary) — 2560 × 1440");
        assert_eq!(en(other), "Screen 2 — 2560 × 1440");
    }

    /// Les longs textes repris des vues gardent leurs mots et leurs
    /// espaces, coupures de ligne du source comprises.
    #[test]
    fn long_texts_keep_their_words() {
        let changed = ServersText::CertificateChanged("jeux.example.org:9000".into());
        assert_eq!(
            changed.text(Lang::Fr),
            "Le certificat présenté par jeux.example.org:9000 n'est pas celui mémorisé à la \
             première connexion. Le serveur a peut-être été réinstallé, ou quelqu'un se fait \
             passer pour lui. Vérifiez l'empreinte auprès de l'admin du serveur (elle est \
             affichée dans ses logs) avant de lui faire confiance."
        );
        assert!(
            changed
                .text(Lang::En)
                .starts_with("The certificate presented by jeux.example.org:9000 is not")
        );
        let mismatch = ServersText::InviteMismatch("h:1".into());
        assert!(
            mismatch
                .text(Lang::Fr)
                .ends_with("vérifiez auprès de l'admin du serveur.")
        );
        assert!(
            mismatch
                .text(Lang::En)
                .ends_with("check with the server's admin.")
        );
        assert_eq!(
            IdentityLabel::TokenHelp.text(Lang::Fr),
            "Au premier démarrage, le serveur affiche dans ses logs un jeton à usage unique. Le \
             premier qui le saisit devient admin."
        );
    }
}
