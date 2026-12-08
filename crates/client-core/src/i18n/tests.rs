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
        assert_eq!(forbidden.text(Lang::Fr), "Action réservée aux admins");
        assert_eq!(forbidden.text(Lang::En), "Admins only");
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
    use crate::known_servers::KnownServersError;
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
    fn server_list_errors_are_translated() {
        let error = ServerListError::Invalid("champ manquant".into());
        let text = english(ErrorText::ServerList(&error), error.to_string());
        assert_eq!(text, "invalid server list: champ manquant");
    }

    #[test]
    fn known_servers_errors_are_translated() {
        let error = KnownServersError::Io(std::io::Error::other("disque plein"));
        let text = english(ErrorText::KnownServers(&error), error.to_string());
        assert_eq!(text, "known servers file: disque plein");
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
            reason: "Admins only".into(),
        };
        assert_eq!(failed.text(Lang::En), "Mute mic: Admins only");
        let failed = AdminText::Failed {
            action: AdminAction::ServerMute,
            reason: "Action réservée aux admins".into(),
        };
        assert_eq!(
            failed.text(Lang::Fr),
            "Coupure du micro : Action réservée aux admins"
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
