//! Add-server form (F01): address (host and port), nickname,
//! optional server password, validation and readable errors. An invitation
//! link, clicked (F105) or pasted into the host (F106), pre-fills
//! the address and brings the fingerprint to pin (F107).

use disvoice_protocol::{DEFAULT_WEBSOCKET_PORT, Nickname, ServerPassword};

use super::field_text::{FieldText, Revisions};
use super::intent::Field;
use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::i18n::{Lang, ServersLabel, ServersText};
use crate::invite::{Invite, InviteError};
use crate::server_list::SavedServer;
use crate::servers::ServerId;

/// Where the add stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormStage {
    /// Saisie en cours.
    Editing,
    /// Validated: the server is entrusted to the manager.
    Submitted,
    /// Connection in progress to this server, to save if it accepts.
    Connecting(ServerId, SavedServer),
}

/// Errors displayed under each field, and at the top of the form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FormErrors {
    pub(crate) host: Option<String>,
    pub(crate) port: Option<String>,
    pub(crate) nickname: Option<String>,
    pub(crate) password: Option<String>,
    /// Server refusal or connection failure.
    pub(crate) general: Option<String>,
}

/// Add-server form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddServerForm {
    pub(crate) host: FieldText,
    pub(crate) port: FieldText,
    pub(crate) nickname: FieldText,
    pub(crate) password: FieldText,
    pub(crate) errors: FormErrors,
    pub(crate) stage: FormStage,
    /// Invitation link that filled the address: its fingerprint is
    /// pinned as long as the address is not modified by hand.
    pub(crate) invite: Option<Invite>,
}

/// Validated input: the connection to open and the fingerprint of the
/// invitation link, to pin from the first connection (F107).
#[derive(Debug, Clone)]
pub(crate) struct Validated {
    pub(crate) request: ConnectRequest,
    pub(crate) pin: Option<Fingerprint>,
}

impl AddServerForm {
    /// Blank form, default port pre-filled.
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            host: FieldText::written("", revisions),
            port: FieldText::written(&DEFAULT_WEBSOCKET_PORT.to_string(), revisions),
            nickname: FieldText::written("", revisions),
            password: FieldText::written("", revisions),
            errors: FormErrors::default(),
            stage: FormStage::Editing,
            invite: None,
        }
    }

    /// Nothing has been typed yet (default port included): a clicked
    /// link can replace this form without losing anything.
    pub(crate) fn is_blank(&self) -> bool {
        self.stage == FormStage::Editing
            && [&self.host, &self.nickname, &self.password]
                .iter()
                .all(|field| field.text().trim().is_empty())
            && self.port.text().trim() == DEFAULT_WEBSOCKET_PORT.to_string()
    }

    /// Form pre-filled by an invitation link (F105): the link's host and
    /// port, its fingerprint displayed; the nickname and the optional
    /// password remain.
    pub(crate) fn from_invite(invite: Invite, revisions: &mut Revisions) -> Self {
        let mut form = Self::new(revisions);
        form.fill(invite, revisions);
        form
    }

    fn fill(&mut self, invite: Invite, revisions: &mut Revisions) {
        let address = invite.address();
        self.host.write(address.host(), revisions);
        self.port.write(&address.port().to_string(), revisions);
        self.errors.host = None;
        self.errors.port = None;
        self.invite = Some(invite);
    }

    /// Input in a form field; `false` if the field is not one.
    /// A valid link pasted into the host fills the address (F106); an
    /// address modified by hand forgets the link.
    pub(crate) fn edit(&mut self, field: Field, text: String, revisions: &mut Revisions) -> bool {
        if field == Field::Host
            && let Ok(invite) = text.parse::<Invite>()
        {
            self.fill(invite, revisions);
            return true;
        }
        let target = match field {
            Field::Host => &mut self.host,
            Field::Port => &mut self.port,
            Field::Nickname => &mut self.nickname,
            Field::Password => &mut self.password,
            Field::MemberQuery
            | Field::GroupName
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search
            | Field::GifName
            | Field::StorageMaxFile
            | Field::StorageTotalQuota
            | Field::StorageMemberQuota
            | Field::StorageAlertPercent
            | Field::CleanupDays
            | Field::CleanupDirectDays
            | Field::MemberNickname
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => return false,
        };
        // The interface also sends back the text the model writes: only a
        // real address change forgets the link.
        if matches!(field, Field::Host | Field::Port) && target.text() != text {
            self.invite = None;
        }
        target.edited(text);
        true
    }

    /// Validates the input: the connection to open, or the displayed errors,
    /// in the interface language.
    pub(crate) fn validate_in(&mut self, lang: Lang) -> Option<Validated> {
        self.errors = FormErrors::default();
        let port = parse_port(self.port.text(), lang);
        let host = self.host.text().trim();
        let label = |label: ServersLabel| label.text(lang).to_owned();
        let address = match (host.is_empty(), &port) {
            (true, _) => Err(label(ServersLabel::HostMissing)),
            // A valid link would already have filled the address (F106): this one
            // does not.
            (false, _) if Invite::looks_like_link(host) => Err(link_error(
                host.parse::<Invite>()
                    .err()
                    .unwrap_or(InviteError::InvalidHost),
                lang,
            )),
            (false, Ok(port)) => ServerAddress::new(host, *port)
                .map_err(|_| label(ServersLabel::HostInvalid))
                .map(Some),
            (false, Err(_)) => Ok(None),
        };
        let nickname = Nickname::new(self.nickname.text().trim())
            .map_err(|_| label(ServersLabel::NicknameInvalid));
        let password = parse_password(self.password.text(), lang);
        match (address, port, nickname, password) {
            (Ok(Some(address)), Ok(_), Ok(nickname), Ok(password)) => {
                let pin = self
                    .invite
                    .as_ref()
                    .filter(|invite| *invite.address() == address)
                    .map(Invite::fingerprint);
                Some(Validated {
                    request: ConnectRequest {
                        address,
                        nickname,
                        password,
                    },
                    pin,
                })
            }
            (address, port, nickname, password) => {
                self.errors.host = address.err();
                self.errors.port = port.err();
                self.errors.nickname = nickname.err();
                self.errors.password = password.err();
                None
            }
        }
    }

    /// The same validation, in French, as the module's tests
    /// check it.
    #[cfg(test)]
    fn validate(&mut self) -> Option<Validated> {
        self.validate_in(Lang::Fr)
    }

    /// Add failure: back to the input with the server's message.
    pub(crate) fn fail(&mut self, message: String) {
        self.stage = FormStage::Editing;
        self.errors.general = Some(message);
    }
}

/// Message of a refused link (F105, F106).
pub(crate) fn link_error(error: InviteError, lang: Lang) -> String {
    ServersText::InviteInvalid(error).text(lang)
}

fn parse_port(text: &str, lang: Lang) -> Result<u16, String> {
    match text.trim().parse::<u16>() {
        Ok(port) if port > 0 => Ok(port),
        _ => Err(ServersLabel::PortInvalid.text(lang).to_owned()),
    }
}

/// Optional password: empty for a public server.
pub(crate) fn parse_password(text: &str, lang: Lang) -> Result<Option<ServerPassword>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    ServerPassword::new(text)
        .map(Some)
        .map_err(|_| ServersLabel::PasswordInvalid.text(lang).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(host: &str, port: &str, nickname: &str, password: &str) -> AddServerForm {
        let mut revisions = Revisions::default();
        let mut form = AddServerForm::new(&mut revisions);
        for (field, text) in [
            (Field::Host, host),
            (Field::Port, port),
            (Field::Nickname, nickname),
            (Field::Password, password),
        ] {
            form.edit(field, text.to_owned(), &mut revisions);
        }
        form
    }

    fn invite_link() -> (Invite, String) {
        let address = crate::address::ServerAddress::new("jeux.example.org", 9000).unwrap();
        let invite = Invite::new(address, Fingerprint::of_certificate(b"certificat"));
        let text = invite.to_string();
        (invite, text)
    }

    #[test]
    fn valid_input_gives_a_connect_request() {
        let validated = form(" Jeux.example.org ", "9000", " alice ", "sésame")
            .validate()
            .unwrap();
        let request = validated.request;
        assert_eq!(request.address.to_string(), "jeux.example.org:9000");
        assert_eq!(request.nickname.as_str(), "alice");
        assert_eq!(request.password.unwrap().as_str(), "sésame");
        assert_eq!(validated.pin, None, "no link, nothing pinned");
        let public = form("h", "7443", "bob", "").validate().unwrap();
        assert!(public.request.password.is_none());
    }

    /// F106: a link pasted into the host fills the address and brings its
    /// fingerprint; the port typed afterwards changes nothing if it is the same.
    #[test]
    fn a_pasted_link_fills_the_address_and_pins_its_fingerprint() {
        let (invite, text) = invite_link();
        let mut pasted = form(&text, "9000", "alice", "");
        assert_eq!(pasted.host.text(), "jeux.example.org");
        assert_eq!(pasted.port.text(), "9000");
        let validated = pasted.validate().unwrap();
        assert_eq!(validated.request.address, *invite.address());
        assert_eq!(validated.pin, Some(invite.fingerprint()));
    }

    /// F107: the fingerprint of a link is valid only for its address.
    #[test]
    fn editing_the_address_forgets_the_link() {
        let (invite, _) = invite_link();
        let mut revisions = Revisions::default();
        let mut form = AddServerForm::from_invite(invite, &mut revisions);
        form.edit(Field::Nickname, "alice".to_owned(), &mut revisions);
        form.edit(Field::Port, "9001".to_owned(), &mut revisions);
        assert_eq!(form.invite, None);
        let validated = form.validate().unwrap();
        assert_eq!(validated.pin, None);
    }

    /// F105, F106: an invalid pasted link is refused with its reason, without
    /// filling anything.
    #[test]
    fn an_invalid_pasted_link_is_explained() {
        let (_, text) = invite_link();
        let mut truncated = form(&text[..text.len() - 10], "9000", "alice", "");
        assert!(truncated.validate().is_none());
        let error = truncated.errors.host.unwrap();
        assert!(error.starts_with("Lien d'invitation invalide"), "{error}");
        assert_eq!(truncated.invite, None);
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

    /// F188: the form messages are written in the requested
    /// language.
    #[test]
    fn messages_follow_the_language() {
        let mut bad = form("", "abc", "a", "");
        assert!(bad.validate_in(Lang::En).is_none());
        assert_eq!(bad.errors.host.as_deref(), Some("Enter the server host"));
        assert_eq!(
            bad.errors.port.as_deref(),
            Some("Invalid port (1 to 65535)")
        );
        assert_eq!(
            bad.errors.nickname.as_deref(),
            Some("The nickname must be 2 to 32 characters, on one line")
        );
        let (_, text) = invite_link();
        let mut truncated = form(&text[..text.len() - 10], "9000", "alice", "");
        assert!(truncated.validate_in(Lang::En).is_none());
        let error = truncated.errors.host.unwrap();
        assert!(error.starts_with("Invalid invite link: "), "{error}");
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
