//! "Roles" tab of the administration (F592 to F595). A role never "inherits":
//! it "also has the rights of" another one.

use disvoice_protocol::ServerRight;

use super::{Lang, en, fr};

/// Label of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolesLabel {
    /// Name of the tab.
    Tab,
    /// Rule of the name of a role.
    NameRule,
    /// Title of the choice of a colour.
    Color,
    /// Title of the choice of the parent.
    Parent,
    /// Under the name of the admins' role.
    AdminLine,
    /// Under the name of the visitors' role.
    VisitorLine,
    /// Under the name of everybody's role.
    EveryoneLine,
    /// Tooltip of the gear of a role.
    Settings,
    /// Tooltip of the trash of a role.
    DeleteHint,
    /// In place of the settings, no role chosen.
    NoRoleChosen,
    /// Title of the rights on the server.
    Rights,
    /// A right on the server (F598).
    Right(ServerRight),
    /// In place of the rights of the admins' role.
    AdminRights,
    /// Title of the list of those who have the role.
    Holders,
    /// Nobody has it.
    Nobody,
    /// Everybody has it.
    Everybody,
    /// The offline ones who have it are being read.
    HoldersRead,
    /// They could not be read.
    HoldersFailed,
    /// Refusal: the name is that of another role.
    NameTaken,
    /// Refusal: the server has all the roles it may have.
    TooMany,
    /// Refusal: the parent chosen already has the rights of the role.
    Cycle,
}

impl RolesLabel {
    /// Text in the given language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::roles::label(self),
            Lang::En => en::roles::label(self),
        }
    }
}

/// Sentence of the tab, with the name of a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolesText {
    /// The role has the rights of this one too.
    AlsoRightsOf(String),
    /// A right comes from this role.
    From(String),
    /// In place of the rights of the visitors' role: what everybody's role,
    /// named, may do.
    VisitorRights(String),
}

impl RolesText {
    /// Text in the given language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::roles::text(self),
            Lang::En => en::roles::text(self),
        }
    }
}
