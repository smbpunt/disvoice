//! Roles of a server and what they give (F592 to F598): a role has a name, a
//! color, and all the rights of its parent on top of its own. The clients
//! never work an inheritance out: they receive their rights as they are.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_CHANGED_MEMBERS, MAX_ROLE_NAME_CHARS, MAX_ROLES};
use crate::error::ValidationError;
use crate::known::{Named, known_list};
use crate::types::ids::{RoleId, UserId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::text::{BoundedText, Edges, Lines, TextRule};

/// Rule for the names of the roles: 1 to 32 characters, one line.
#[derive(Debug)]
pub enum RoleNameRule {}
impl TextRule for RoleNameRule {
    const FIELD: &'static str = "name";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_ROLE_NAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Name of a role, unique on its server whatever the case.
pub type RoleName = BoundedText<RoleNameRule>;

/// Comparison key of the name of a role: two names with the same key are the
/// same one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoleNameKey(String);

impl RoleNameKey {
    /// Content of the key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl BoundedText<RoleNameRule> {
    /// Uniqueness key of the name (case-insensitive).
    pub fn key(&self) -> RoleNameKey {
        RoleNameKey(self.as_str().to_lowercase())
    }
}

/// Color of a role, one of the nine of the palette. In JSON: its name, as
/// `"blue"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleColor {
    /// White.
    White,
    /// Blue.
    Blue,
    /// Green.
    Green,
    /// Purple.
    Purple,
    /// Pink.
    Pink,
    /// Orange.
    Orange,
    /// Turquoise.
    Turquoise,
    /// Yellow.
    Yellow,
    /// Gray.
    Gray,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl RoleColor {
    /// The nine colors, in the order of the palette.
    pub const ALL: [Self; 9] = [
        Self::White,
        Self::Blue,
        Self::Green,
        Self::Purple,
        Self::Pink,
        Self::Orange,
        Self::Turquoise,
        Self::Yellow,
        Self::Gray,
    ];
}

/// What a role is (F593). In JSON: `"admin"`, `"visitor"`, `"everyone"` or
/// `"custom"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleKind {
    /// Built-in: may do everything.
    Admin,
    /// Built-in: whoever was given no role. Never given nor taken.
    Visitor,
    /// Built-in: everybody has it.
    Everyone,
    /// Created by the admins; deletable.
    Custom,
}

/// Right on the server that a role gives (F598). In JSON: its name, as
/// `"manage_channels"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerRight {
    /// Create, rename, move and delete channels and categories.
    ManageChannels,
    /// Delete messages and previews, pin, clear reactions.
    ModerateMessages,
    /// Mute, move and remove from voice, stop videos and playbacks.
    ModerateVoice,
    /// Change profiles, kick, ban and unban.
    ManageMembers,
    /// Give roles and take them back, within F594.
    GiveRoles,
    /// Import, rename and remove the GIFs of the library.
    ManageGifs,
    /// See the members and write to them.
    SeeMembers,
}

impl ServerRight {
    /// The seven rights, in the order of the settings of a role.
    pub const ALL: [Self; 7] = [
        Self::ManageChannels,
        Self::ModerateMessages,
        Self::ModerateVoice,
        Self::ManageMembers,
        Self::GiveRoles,
        Self::ManageGifs,
        Self::SeeMembers,
    ];
}

impl Named for ServerRight {
    type Word = Self;
    const AT: &'static str = "";
}

/// Rule for a set of rights: each once.
#[derive(Debug)]
pub enum ServerRightsRule {}
impl ListRule for ServerRightsRule {
    type Item = ServerRight;
    const FIELD: &'static str = "rights";
    const MIN: usize = 0;
    const MAX: usize = ServerRight::ALL.len();
    fn check(items: &[ServerRight]) -> Result<(), ValidationError> {
        unique_by(items, |right| *right, Self::FIELD)
    }
}

/// Set of rights on the server.
pub type ServerRights = BoundedList<ServerRightsRule>;

/// Does a role give a right by itself? In JSON: `"given"` or `"not_given"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightState {
    /// The role gives it.
    Given,
    /// The role does not give it by itself; its parent still may.
    NotGiven,
}

/// What protects a member from those who are not admins (F594, F598). In
/// JSON: `"admin"`, `"manage_members"` or `"give_roles"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protection {
    /// They are an admin: nothing can be done against them.
    Admin,
    /// They manage the members: neither their profile nor their presence can
    /// be touched.
    ManageMembers,
    /// They give roles: none of theirs can be taken back.
    GiveRoles,
}

impl Named for Protection {
    type Word = Self;
    const AT: &'static str = "";
}

/// Rule for the protections of a member: each once.
#[derive(Debug)]
pub enum ProtectionsRule {}
impl ListRule for ProtectionsRule {
    type Item = Protection;
    const FIELD: &'static str = "protections";
    const MIN: usize = 0;
    const MAX: usize = 3;
    fn check(items: &[Protection]) -> Result<(), ValidationError> {
        unique_by(items, |protection| *protection, Self::FIELD)
    }
}

/// What protects a member; empty: nothing.
pub type Protections = BoundedList<ProtectionsRule>;

/// Rule for the roles someone has: at least one, each once.
#[derive(Debug)]
pub enum HeldRolesRule {}
impl ListRule for HeldRolesRule {
    type Item = RoleId;
    const FIELD: &'static str = "roles";
    const MIN: usize = 1;
    const MAX: usize = MAX_ROLES;
    fn check(items: &[RoleId]) -> Result<(), ValidationError> {
        unique_by(items, |role| *role, Self::FIELD)
    }
}

/// Roles given to someone, the highest first, or the visitor role alone. The
/// role of everybody is not repeated.
pub type HeldRoles = BoundedList<HeldRolesRule>;

/// Rule for a list of roles: each once.
#[derive(Debug)]
pub enum RoleIdsRule {}
impl ListRule for RoleIdsRule {
    type Item = RoleId;
    const FIELD: &'static str = "roles";
    const MIN: usize = 0;
    const MAX: usize = MAX_ROLES;
    fn check(items: &[RoleId]) -> Result<(), ValidationError> {
        unique_by(items, |role| *role, Self::FIELD)
    }
}

/// List of roles.
pub type RoleIds = BoundedList<RoleIdsRule>;

impl RoleIds {
    /// The same roles in the order of their identifiers, in which two lists
    /// that say the same are equal.
    pub fn sorted(self) -> Self {
        self.in_order()
    }
}

/// The roles of a member and what they protect them from, whether they are
/// connected or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    /// Their roles, the highest first: the first one is shown with them.
    pub roles: HeldRoles,
    /// What protects them from those who are not admins.
    #[serde(deserialize_with = "known_list")]
    pub protections: Protections,
}

impl Standing {
    /// Is this member protected this way?
    pub fn has(&self, protection: Protection) -> bool {
        self.protections.as_slice().contains(&protection)
    }
}

/// A member and what they just became.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberStanding {
    /// Member, connected or not.
    pub user_id: UserId,
    /// Their roles, and what protects them.
    #[serde(flatten)]
    pub standing: Standing,
}

/// Rule for the members of a `member_roles_changed`: each once.
#[derive(Debug)]
pub enum ChangedMembersRule {}
impl ListRule for ChangedMembersRule {
    type Item = MemberStanding;
    const FIELD: &'static str = "members";
    const MIN: usize = 1;
    const MAX: usize = MAX_CHANGED_MEMBERS;
    fn check(items: &[MemberStanding]) -> Result<(), ValidationError> {
        unique_by(items, |member| member.user_id, Self::FIELD)
    }
}

/// Members whose roles changed.
pub type ChangedMembers = BoundedList<ChangedMembersRule>;

/// What everybody knows of a role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleInfo {
    /// Role.
    pub id: RoleId,
    /// Name.
    pub name: RoleName,
    /// Color.
    pub color: RoleColor,
    /// Built-in, or created by the admins.
    pub kind: RoleKind,
}

impl Named for RoleInfo {
    type Word = RoleKind;
    const AT: &'static str = "/kind";
}

/// Rule for the roles of a server: each once.
#[derive(Debug)]
pub enum RoleListRule {}
impl ListRule for RoleListRule {
    type Item = RoleInfo;
    const FIELD: &'static str = "roles";
    const MIN: usize = 0;
    const MAX: usize = MAX_ROLES;
    fn check(items: &[RoleInfo]) -> Result<(), ValidationError> {
        unique_by(items, |role| role.id, Self::FIELD)
    }
}

/// Roles of a server, the highest first.
pub type RoleList = BoundedList<RoleListRule>;

/// Settings of a role, for the admins alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleSettings {
    /// Role.
    pub role_id: RoleId,
    /// Role whose rights it has too; `null` for a built-in one.
    #[serde(deserialize_with = "Option::deserialize")]
    pub parent_id: Option<RoleId>,
    /// Rights it gives by itself, without those of its parent.
    #[serde(deserialize_with = "known_list")]
    pub rights: ServerRights,
}

/// Rule for the settings of the roles: each once.
#[derive(Debug)]
pub enum RoleSettingsRule {}
impl ListRule for RoleSettingsRule {
    type Item = RoleSettings;
    const FIELD: &'static str = "settings";
    const MIN: usize = 0;
    const MAX: usize = MAX_ROLES;
    fn check(items: &[RoleSettings]) -> Result<(), ValidationError> {
        unique_by(items, |settings| settings.role_id, Self::FIELD)
    }
}

/// Settings of the roles, in the order of the list.
pub type RoleSettingsList = BoundedList<RoleSettingsRule>;

/// What the session may do on the server.
///
/// In JSON: `{"kind":"admin","settings":[…]}` or
/// `{"kind":"member","rights":[…],"may_give":[…]}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Access {
    /// Everything: every right, and every role to give but the visitors' and
    /// everybody's.
    Admin {
        /// Parents and rights of the roles.
        settings: RoleSettingsList,
    },
    /// What their roles give.
    Member {
        /// Their rights on the server, parents included.
        #[serde(deserialize_with = "known_list")]
        rights: ServerRights,
        /// Roles they may give now (F594), the highest first.
        may_give: RoleIds,
    },
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Roles of the server as the session sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolesView {
    /// Every role, the highest first.
    #[serde(deserialize_with = "known_list")]
    pub list: RoleList,
    /// What the session may do.
    pub access: Access,
}
