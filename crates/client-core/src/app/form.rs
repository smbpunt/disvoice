//! Formulaire d'ajout d'un serveur (F01) : adresse (hôte et port), pseudo,
//! mot de passe serveur facultatif, validation et erreurs lisibles.

use disvoice_protocol::{DEFAULT_WEBSOCKET_PORT, Nickname, ServerPassword};

use super::field_text::{FieldText, Revisions};
use super::intent::Field;
use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::server_list::SavedServer;
use crate::servers::ServerId;

/// Où en est l'ajout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormStage {
    /// Saisie en cours.
    Editing,
    /// Validé : le serveur est confié au gestionnaire.
    Submitted,
    /// Connexion en cours vers ce serveur, à enregistrer s'il accepte.
    Connecting(ServerId, SavedServer),
}

/// Erreurs affichées sous chaque champ, et en tête du formulaire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FormErrors {
    pub(crate) host: Option<String>,
    pub(crate) port: Option<String>,
    pub(crate) nickname: Option<String>,
    pub(crate) password: Option<String>,
    /// Refus du serveur ou échec de connexion.
    pub(crate) general: Option<String>,
}

/// Formulaire d'ajout d'un serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddServerForm {
    pub(crate) host: FieldText,
    pub(crate) port: FieldText,
    pub(crate) nickname: FieldText,
    pub(crate) password: FieldText,
    pub(crate) errors: FormErrors,
    pub(crate) stage: FormStage,
}

impl AddServerForm {
    /// Formulaire vierge, port par défaut prérempli.
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            host: FieldText::written("", revisions),
            port: FieldText::written(&DEFAULT_WEBSOCKET_PORT.to_string(), revisions),
            nickname: FieldText::written("", revisions),
            password: FieldText::written("", revisions),
            errors: FormErrors::default(),
            stage: FormStage::Editing,
        }
    }

    /// Saisie dans un champ du formulaire ; `false` si le champ n'en est pas.
    pub(crate) fn edit(&mut self, field: Field, text: String) -> bool {
        let target = match field {
            Field::Host => &mut self.host,
            Field::Port => &mut self.port,
            Field::Nickname => &mut self.nickname,
            Field::Password => &mut self.password,
            Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration => return false,
        };
        target.edited(text);
        true
    }

    /// Valide la saisie : la requête de connexion, ou les erreurs affichées.
    pub(crate) fn validate(&mut self) -> Option<ConnectRequest> {
        self.errors = FormErrors::default();
        let port = parse_port(self.port.text());
        let host = self.host.text().trim();
        let address = match (host.is_empty(), &port) {
            (true, _) => Err("Indiquez l'hôte du serveur".to_owned()),
            (false, Ok(port)) => ServerAddress::new(host, *port)
                .map_err(|_| "Hôte invalide".to_owned())
                .map(Some),
            (false, Err(_)) => Ok(None),
        };
        let nickname = Nickname::new(self.nickname.text().trim())
            .map_err(|_| "Le pseudo doit faire de 2 à 32 caractères, sur une ligne".to_owned());
        let password = parse_password(self.password.text());
        match (address, port, nickname, password) {
            (Ok(Some(address)), Ok(_), Ok(nickname), Ok(password)) => Some(ConnectRequest {
                address,
                nickname,
                password,
            }),
            (address, port, nickname, password) => {
                self.errors.host = address.err();
                self.errors.port = port.err();
                self.errors.nickname = nickname.err();
                self.errors.password = password.err();
                None
            }
        }
    }

    /// Échec de l'ajout : retour à la saisie avec le message du serveur.
    pub(crate) fn fail(&mut self, message: String) {
        self.stage = FormStage::Editing;
        self.errors.general = Some(message);
    }
}

fn parse_port(text: &str) -> Result<u16, String> {
    match text.trim().parse::<u16>() {
        Ok(port) if port > 0 => Ok(port),
        _ => Err("Port invalide (1 à 65535)".to_owned()),
    }
}

/// Mot de passe facultatif : vide pour un serveur public.
pub(crate) fn parse_password(text: &str) -> Result<Option<ServerPassword>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    ServerPassword::new(text)
        .map(Some)
        .map_err(|_| "Mot de passe invalide (128 caractères au plus, sur une ligne)".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(host: &str, port: &str, nickname: &str, password: &str) -> AddServerForm {
        let mut form = AddServerForm::new(&mut Revisions::default());
        form.edit(Field::Host, host.to_owned());
        form.edit(Field::Port, port.to_owned());
        form.edit(Field::Nickname, nickname.to_owned());
        form.edit(Field::Password, password.to_owned());
        form
    }

    #[test]
    fn valid_input_gives_a_connect_request() {
        let request = form(" Jeux.example.org ", "9000", " alice ", "sésame")
            .validate()
            .unwrap();
        assert_eq!(request.address.to_string(), "jeux.example.org:9000");
        assert_eq!(request.nickname.as_str(), "alice");
        assert_eq!(request.password.unwrap().as_str(), "sésame");
        let public = form("h", "7443", "bob", "").validate().unwrap();
        assert!(public.password.is_none());
    }

    #[test]
    fn each_invalid_field_gets_its_message() {
        let mut bad = form("", "0", "a", "");
        assert!(bad.validate().is_none());
        assert!(bad.errors.host.is_some());
        assert!(bad.errors.port.is_some());
        assert!(bad.errors.nickname.is_some());
        assert!(bad.errors.password.is_none());
        let mut bad_port = form("h", "abc", "alice", "");
        assert!(bad_port.validate().is_none());
        assert_eq!(bad_port.errors.host, None);
        assert!(bad_port.errors.port.is_some());
    }

    #[test]
    fn failure_returns_to_editing() {
        let mut form = form("h", "1", "alice", "");
        form.stage = FormStage::Submitted;
        form.fail("Ce pseudo est déjà pris".to_owned());
        assert_eq!(form.stage, FormStage::Editing);
        assert!(form.errors.general.is_some());
    }
}
