//! What the two sides of a connection do not know of each other (F622 to
//! F624): which one is too old (F623), a request the server does not know,
//! a value a newer server says and this version does not know. Said here only,
//! so that a same case reads the same everywhere.

use super::Lang;

/// Text about a difference of versions, without a final full stop: it may
/// follow « … : » or end a sentence of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionText {
    /// The server is too old for this client (F623).
    ServerOutdated,
    /// This client is too old for the server (F623).
    ClientOutdated,
    /// The server does not know what it is asked (`unsupported_request`, F624).
    UnknownRequest,
    /// The server refused, for a reason this version does not know.
    UnknownRefusal,
    /// The server closed the session, for a reason this version does not know.
    UnknownDisconnection,
    /// A setting read from a newer server, that this version cannot write back
    /// (F622).
    UnknownValue,
    /// In place of the text of a message of a kind this version does not know.
    UnknownMessage,
}

impl VersionText {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => self.french(),
            Lang::En => self.english(),
        }
    }

    fn french(self) -> &'static str {
        match self {
            Self::ServerOutdated => {
                "Ce serveur utilise une version trop ancienne de Disvoice : demandez à son admin \
                 de le mettre à jour"
            }
            Self::ClientOutdated => {
                "Votre version de Disvoice est trop ancienne pour ce serveur : mettez \
                 l'application à jour"
            }
            Self::UnknownRequest => {
                "Ce serveur ne connaît pas cette action : il doit être mis à jour"
            }
            Self::UnknownRefusal => {
                "Le serveur a refusé, pour une raison que votre version de Disvoice ne connaît \
                 pas : mettez l'application à jour"
            }
            Self::UnknownDisconnection => {
                "Le serveur vous a déconnecté, pour une raison que votre version de Disvoice ne \
                 connaît pas : mettez l'application à jour"
            }
            Self::UnknownValue => {
                "Votre version de Disvoice ne connaît pas ce réglage : mettez l'application à \
                 jour pour le changer"
            }
            Self::UnknownMessage => {
                "Message non pris en charge : mettez l'application à jour pour le lire"
            }
        }
    }

    fn english(self) -> &'static str {
        match self {
            Self::ServerOutdated => {
                "This server runs a version of Disvoice that is too old: ask its admin to update it"
            }
            Self::ClientOutdated => {
                "Your version of Disvoice is too old for this server: update the app"
            }
            Self::UnknownRequest => "This server does not know this action: it must be updated",
            Self::UnknownRefusal => {
                "The server refused, for a reason that your version of Disvoice does not know: \
                 update the app"
            }
            Self::UnknownDisconnection => {
                "The server disconnected you, for a reason that your version of Disvoice does not \
                 know: update the app"
            }
            Self::UnknownValue => {
                "Your version of Disvoice does not know this setting: update the app to change it"
            }
            Self::UnknownMessage => "Unsupported message: update the app to read it",
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ErrorCode;

    use super::*;
    use crate::app::TimeZoneChoice;
    use crate::i18n::ConnectionText;
    use crate::servers::{Outdated, RequestError, StopReason};

    const ZONE: TimeZoneChoice = TimeZoneChoice::Fixed(0);

    /// F623: stopped by the versions, the text names the side to update, in
    /// both languages, wherever the refusal comes from.
    #[test]
    fn the_side_to_update_is_named() {
        let server = 99;
        let stopped = |outdated| {
            let reason = StopReason::UnsupportedVersion { outdated, server };
            ConnectionText::Stopped(reason, ZONE)
        };
        let refused = ErrorCode::UnsupportedVersion {
            server_version: server,
        };
        let cases = [
            (stopped(Outdated::Server), VersionText::ServerOutdated),
            (stopped(Outdated::Client), VersionText::ClientOutdated),
            (
                ConnectionText::Refusal(refused, ZONE),
                VersionText::ClientOutdated,
            ),
        ];
        for (shown, expected) in cases {
            for lang in [Lang::Fr, Lang::En] {
                let shown = shown.text(lang);
                assert!(shown.contains(expected.text(lang)), "{shown}");
            }
        }
        let server = VersionText::ServerOutdated.text(Lang::Fr);
        assert!(server.contains("demandez à son admin"), "{server}");
        let client = VersionText::ClientOutdated.text(Lang::Fr);
        assert!(client.contains("mettez l'application à jour"), "{client}");
    }

    /// F622, F624: an action the server does not know, a frame it cannot read,
    /// a refusal and a value this version does not know: four texts.
    #[test]
    fn each_unknown_thing_has_its_own_text() {
        let refused = |code| RequestError::Rejected(code);
        for lang in [Lang::Fr, Lang::En] {
            let text = |error| ConnectionText::Request(error, ZONE).text(lang);
            let texts = [
                text(refused(ErrorCode::UnsupportedRequest)),
                text(refused(ErrorCode::Unknown)),
                text(RequestError::UnknownValue),
                text(refused(ErrorCode::MalformedMessage)),
            ];
            let expected = [
                VersionText::UnknownRequest,
                VersionText::UnknownRefusal,
                VersionText::UnknownValue,
            ];
            for (shown, expected) in texts.iter().zip(expected) {
                assert!(shown.contains(expected.text(lang)), "{shown}");
            }
            assert!(
                !expected
                    .iter()
                    .any(|text| texts[3].contains(text.text(lang)))
            );
        }
    }
}
