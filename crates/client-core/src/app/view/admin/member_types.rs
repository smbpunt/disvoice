//! "Members" tab of the administration (F584 to F586), as the interface
//! draws it. The row of an offline member says nothing of an invisible one:
//! both are made of the same fields.

use disvoice_protocol::{PublicKey, UserId};

use super::super::super::intent::{BanChoice, CardTarget};
use super::super::super::model::photos::PhotoKey;
use super::super::super::monogram::Monogram;
use super::super::{ActionView, ConfirmView, FieldView, NameView, SelectView};

/// "Members" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMembersView {
    /// Search over the three groups.
    pub search: MemberSearchView,
    /// « En ligne · 3 ».
    pub online: MemberGroupView<AdminMemberView>,
    /// « Hors ligne · 12 ».
    pub offline: MemberGroupView<AdminMemberView>,
    /// « Bannis · 1 », absent when there are none.
    pub banned: Option<MemberGroupView<BannedView>>,
    /// The lists were refused or lost: why, and « Réessayer ».
    pub failed: Option<(String, ActionView)>,
}

/// The search of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberSearchView {
    /// What is typed.
    pub field: FieldView,
    /// The cross that empties it, once something is typed.
    pub clear: Option<ActionView>,
}

/// A group of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberGroupView<R> {
    /// Its name and its number, that of the results during a search; the
    /// name alone until the server has answered.
    pub title: String,
    /// Its rows, in order.
    pub rows: Vec<R>,
    /// A page on its way, or nobody.
    pub note: Option<String>,
    /// « Voir plus ».
    pub more: Option<ActionView>,
}

/// Row of a member, connected or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMemberView {
    /// Member.
    pub id: UserId,
    /// Their card, which their picture opens over the page (F587).
    pub card: CardTarget,
    /// Nickname and its pencil.
    pub name: NameView,
    /// Initials and tint (F160).
    pub monogram: Monogram,
    /// Picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// Last time they were seen, offline and with a known date.
    pub seen: Option<String>,
    /// My own role, « Admin (vous) »: nothing changes on my row.
    pub me: Option<String>,
    /// What an admin may do to them; nothing on my row.
    pub commands: Option<MemberCommandsView>,
    /// Their ban being prepared, under their row.
    pub ban: Option<BanView>,
}

/// What an admin may do to a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberCommandsView {
    /// Their role: member or admin.
    pub role: SelectView,
    /// « Expulser », in two presses, when they are connected.
    pub kick: Option<ConfirmView>,
    /// « Bannir »: opens the choice under the row.
    pub ban: ActionView,
}

/// Ban duration offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanOption {
    /// Choice.
    pub choice: BanChoice,
    /// Label.
    pub label: String,
    /// Current choice.
    pub selected: bool,
}

/// Ban being prepared (F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanView {
    /// Durations offered.
    pub choices: Vec<BanOption>,
    /// Duration typed, displayed for the "other duration" choice.
    pub custom: Option<FieldView>,
    /// Invalid duration.
    pub error: Option<String>,
}

/// Row of a banned identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannedView {
    /// The identity banned.
    pub key: PublicKey,
    /// Card of the member; `None` for who never came.
    pub card: Option<CardTarget>,
    /// Nickname, or the start of the key of who never came.
    pub name: String,
    /// Initials and tint.
    pub monogram: Monogram,
    /// Picture, once in memory.
    pub photo: Option<PhotoKey>,
    /// End of the ban.
    pub until: String,
    /// « Lever le bannissement », in one click.
    pub lift: ActionView,
}

impl AdminMembersView {
    /// The members with a row, connected first.
    pub fn members(&self) -> impl Iterator<Item = &AdminMemberView> {
        self.online.rows.iter().chain(&self.offline.rows)
    }

    /// The ban being prepared, if its row is on screen.
    pub fn ban(&self) -> Option<&BanView> {
        self.members().find_map(|member| member.ban.as_ref())
    }
}
