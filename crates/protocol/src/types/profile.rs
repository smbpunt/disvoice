//! Profile of a member (F277 to F314): status, tagline, links, the parts
//! enabled by the server and the profile read by `fetch_profile`.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};

use crate::constants::{MAX_LINK_HANDLE_CHARS, MAX_PROFILE_LINKS, MAX_TAGLINE_CHARS};
use crate::error::ValidationError;
use crate::known::{Named, known_elements};
use crate::types::avatar::AvatarId;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::direct_members::DirectAvailability;
use crate::types::ids::UserId;
use crate::types::roles::Standing;
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, Nickname, TextRule};
use crate::types::values::Timestamp;

/// Status of a connected session (F284). In JSON: `"online"`, `"away"`,
/// `"do_not_disturb"` or `"invisible"`. A session only reads `"invisible"`
/// about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Online.
    Online,
    /// Away, chosen or automatic (F288).
    Away,
    /// Do not disturb: no interface sound (F291).
    DoNotDisturb,
    /// Seen as offline by the others, except in voice (F286).
    Invisible,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Rule for taglines: 1 to 100 characters, one line, no edge whitespace
/// (F293).
#[derive(Debug)]
pub enum TaglineRule {}
impl TextRule for TaglineRule {
    const FIELD: &'static str = "tagline";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_TAGLINE_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Plain;
}

/// Short plain text of a profile (F293); "no tagline" is `null`.
pub type Tagline = BoundedText<TaglineRule>;

/// Site of a profile link, from the allowed list (F294). The address is
/// not in the protocol: the client builds it from the site and the handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkSite {
    /// GitHub.
    Github,
    /// GitLab.
    Gitlab,
    /// Twitch.
    Twitch,
    /// YouTube.
    Youtube,
    /// X.
    X,
    /// Bluesky.
    Bluesky,
    /// Instagram.
    Instagram,
    /// TikTok.
    Tiktok,
    /// Steam.
    Steam,
    /// Reddit.
    Reddit,
    /// LinkedIn.
    Linkedin,
}

/// Rule for link handles: 1 to 64 characters among `A-Z a-z 0-9 . _ -`,
/// neither starting nor ending with a dot (F294).
#[derive(Debug)]
pub enum LinkHandleRule {}
impl TextRule for LinkHandleRule {
    const FIELD: &'static str = "handle";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_LINK_HANDLE_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Handle;
}

/// Account name on a site of the list.
pub type LinkHandle = BoundedText<LinkHandleRule>;

/// Link of a profile: a site of the list and an account name, never an
/// address. In JSON: `{"site":"github","handle":"alice"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileLink {
    /// Site.
    pub site: LinkSite,
    /// Account name on the site.
    pub handle: LinkHandle,
}

impl ProfileLink {
    /// Same site and same account name, ASCII case ignored: two such
    /// links are duplicates in a [`ProfileLinks`], and `remove_link` finds
    /// the link to remove by this rule.
    pub fn same_as(&self, other: &Self) -> bool {
        self.site == other.site
            && self
                .handle
                .as_str()
                .eq_ignore_ascii_case(other.handle.as_str())
    }
}

impl Named for ProfileLink {
    type Word = LinkSite;
    const AT: &'static str = "/site";
}

/// Links of a profile: 0 to `MAX_PROFILE_LINKS`, without duplicates (same
/// site and same account name, case ignored), in the order chosen by the
/// member. In JSON: a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<ProfileLink>", into = "Vec<ProfileLink>")]
pub struct ProfileLinks(Vec<ProfileLink>);

impl ProfileLinks {
    /// Validates and builds the list.
    pub fn new(links: Vec<ProfileLink>) -> Result<Self, ValidationError> {
        if links.len() > MAX_PROFILE_LINKS {
            return Err(ValidationError::OutOfRange {
                field: "links",
                min: 0,
                max: MAX_PROFILE_LINKS as u64,
                actual: links.len() as u64,
            });
        }
        let duplicate = links
            .iter()
            .enumerate()
            .any(|(index, link)| links[..index].iter().any(|other| other.same_as(link)));
        if duplicate {
            return Err(ValidationError::Duplicate { field: "links" });
        }
        Ok(Self(links))
    }

    /// Links, in the order chosen by the member.
    pub fn as_slice(&self) -> &[ProfileLink] {
        &self.0
    }
}

impl TryFrom<Vec<ProfileLink>> for ProfileLinks {
    type Error = ValidationError;
    fn try_from(links: Vec<ProfileLink>) -> Result<Self, Self::Error> {
        Self::new(links)
    }
}

impl From<ProfileLinks> for Vec<ProfileLink> {
    fn from(links: ProfileLinks) -> Self {
        links.0
    }
}

/// The links to a site that this version knows.
fn known_links<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ProfileLinks, D::Error> {
    ProfileLinks::new(known_elements(deserializer)?).map_err(D::Error::custom)
}

/// Rule for counts of members or messages: 0 to 2³²−1.
#[derive(Debug)]
pub enum MemberCountRule {}
impl RangeRule for MemberCountRule {
    const FIELD: &'static str = "count";
    const MIN: u64 = 0;
    const MAX: u64 = u32::MAX as u64;
}

/// Number of members of the server (F314) or of messages of a member
/// (F307).
pub type MemberCount = BoundedInt<MemberCountRule>;

/// Is a part of the profile enabled by the server (F312)? In JSON:
/// `"enabled"` or `"disabled"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureState {
    /// Enabled; default value.
    #[default]
    Enabled,
    /// Disabled: what is stored is kept, members can no longer change it.
    Disabled,
}

/// Parts of the profile enabled by the server (F312).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProfileFeatures {
    /// Profile pictures.
    pub photos: FeatureState,
    /// Links.
    pub links: FeatureState,
    /// Taglines.
    pub taglines: FeatureState,
}

/// What an admin just did to my profile (F283, F296, F302). In JSON:
/// `"nickname_changed"`, `"tagline_cleared"`, `"link_removed"` or
/// `"avatar_removed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileModeration {
    /// My nickname was changed.
    NicknameChanged,
    /// My tagline was removed.
    TaglineCleared,
    /// One of my links was removed.
    LinkRemoved,
    /// My profile picture was removed.
    AvatarRemoved,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Profile of a member, in answer to `fetch_profile` (F307).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Member.
    pub user_id: UserId,
    /// Current nickname.
    pub nickname: Nickname,
    /// Their roles, and what protects them.
    #[serde(flatten)]
    pub standing: Standing,
    /// Status shown to the requester; `null`: offline, or invisible for
    /// someone else than the member (F286).
    #[serde(deserialize_with = "Option::deserialize")]
    pub status: Option<Status>,
    /// Tagline; `null`: none, or taglines disabled for a member.
    #[serde(deserialize_with = "Option::deserialize")]
    pub tagline: Option<Tagline>,
    /// Links; empty when links are disabled for a member.
    #[serde(deserialize_with = "known_links")]
    pub links: ProfileLinks,
    /// Profile picture; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
    /// First connection of the identity to the server.
    pub member_since: Timestamp,
    /// Messages of the member still present, all channels included.
    pub message_count: MemberCount,
    /// Can the requester open a direct message with the member (F378)?
    /// `available` on one's own profile.
    pub direct: DirectAvailability,
}
