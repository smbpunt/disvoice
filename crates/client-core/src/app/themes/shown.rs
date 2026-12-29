//! Which theme applies (F161, F162, F493, F504, F508, F510, F511), as pure
//! functions: the only rule there is.

use disvoice_theme::BuiltIn;

use super::library::ImportedId;
use crate::address::ServerAddress;
use crate::app::interface_prefs::{Appearance, ServerThemes, ThemeChoice};
use crate::app::model::Screen;
use crate::app::panels::Panel;
use crate::servers::ServerId;

/// What decides of the theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scene {
    /// Address of the server whose theme may apply: the one [`themed_server`]
    /// gives.
    pub(crate) server: Option<ServerAddress>,
    /// Theme the member chose.
    pub(crate) choice: ThemeChoice,
    /// Appearance of the system.
    pub(crate) system: Appearance,
}

impl Scene {
    /// Outside any server: the theme of the member alone.
    pub(crate) fn of_member(choice: ThemeChoice, system: Appearance) -> Self {
        Self {
            server: None,
            choice,
            system,
        }
    }
}

/// The server whose theme may apply: the one on screen (F508), whatever is
/// open over it, except the settings page. That page, "Home" and "Your
/// servers" never take the theme of a server (F511): the box that ignores
/// them stays readable, whatever they are.
pub(crate) fn themed_server(
    screen: Screen,
    panel: Option<&Panel>,
    themes: ServerThemes,
) -> Option<ServerId> {
    match themes {
        ServerThemes::Followed => {}
        ServerThemes::Ignored => return None,
    }
    match panel {
        Some(Panel::Settings(_)) => return None,
        Some(
            Panel::Admin(_)
            | Panel::Token(_)
            | Panel::MemberCard(_)
            | Panel::Music(_)
            | Panel::Group(_),
        )
        | None => {}
    }
    match screen {
        Screen::Server(server) => Some(server),
        Screen::Home | Screen::Servers => None,
    }
}

/// A theme that may be at hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Candidate {
    /// That of the server at this address.
    Server(ServerAddress),
    /// One of the five of Disvoice.
    BuiltIn(BuiltIn),
    /// An imported one.
    Imported(ImportedId),
}

/// Themes that suit, by order of preference: that of the server, the one the
/// member chose, then that of the system, which also stands in for a chosen
/// one that cannot be read.
pub(super) fn candidates(scene: &Scene) -> impl Iterator<Item = Candidate> {
    let system = match scene.system {
        Appearance::Light => BuiltIn::Light,
        Appearance::Dark => BuiltIn::Dark,
    };
    let chosen = match scene.choice {
        ThemeChoice::Imported(id) => Candidate::Imported(id),
        ThemeChoice::System => Candidate::BuiltIn(system),
        ThemeChoice::Light => Candidate::BuiltIn(BuiltIn::Light),
        ThemeChoice::Dark => Candidate::BuiltIn(BuiltIn::Dark),
        ThemeChoice::Neon => Candidate::BuiltIn(BuiltIn::Neon),
        ThemeChoice::BlackAndRed => Candidate::BuiltIn(BuiltIn::BlackAndRed),
        ThemeChoice::LightLines => Candidate::BuiltIn(BuiltIn::LightLines),
    };
    let server = scene.server.clone().map(Candidate::Server);
    server
        .into_iter()
        .chain([chosen, Candidate::BuiltIn(system)])
}
