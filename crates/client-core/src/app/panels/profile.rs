//! "Profile" tab of the settings (F304): the connected server whose
//! profile is shown, what is typed for it (nickname, tagline, links), the
//! chosen picture until it is sent, the state of each saved part, and the
//! identity export and import (F63). Pure state: the model sends.

use disvoice_protocol::{FeatureState, LinkSite, Nickname, Profile, ProfileFeatures, ProfileLink};

use super::super::field_text::{Changes, FieldText, Revisions};
use super::super::focus::ProfileEntry;
use super::super::intent::{DirectIntent, Field, Intent};
use super::identity::IdentityPanel;
use crate::i18n::Translated;
use crate::profile::{LinkRefusal, PhotoRefusal, PreparedPhoto};
use crate::servers::ServerId;

/// A part of my profile saved from the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfilePart {
    /// `set_nickname` (F278).
    Nickname,
    /// `set_tagline` (F293).
    Tagline,
    /// `set_links` (F294).
    Links,
    /// `set_avatar` (F297).
    Photo,
    /// `remove_avatar` (F302).
    RemovePhoto,
}

/// Where a saved part stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum PartState {
    /// Nothing sent since the tab opened, or since the last edit.
    #[default]
    Idle,
    /// Sent, answer awaited.
    Saving,
    /// Accepted by the server.
    Saved,
    /// Refused, or not sent, and why.
    Failed(Translated),
}

/// The picture chosen in the tab, until it is sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum PhotoStage {
    /// Nothing chosen.
    #[default]
    Idle,
    /// Being prepared outside the engine task, by its ticket.
    Preparing(u64),
    /// Refused by the client (F297): nothing is sent.
    Refused(PhotoRefusal),
    /// Prepared and shown: "Save" sends it, "Cancel" forgets it. The
    /// ticket names its preview.
    Preview(u64, PreparedPhoto),
}

/// My profile on the shown server, as read with `fetch_profile`. Until
/// it is read, nothing of it can be changed: a save would overwrite what
/// the server holds with an empty form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reading {
    /// Being read.
    Pending,
    /// The reading failed, and why: it can be tried again.
    Failed(Translated),
    /// Read: my profile as the server last gave it.
    Read(Profile),
}

/// The state of each saved part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Parts {
    pub(crate) nickname: PartState,
    pub(crate) tagline: PartState,
    pub(crate) links: PartState,
    /// Sending, then removing, the picture.
    pub(crate) photo: PartState,
}

impl Parts {
    pub(crate) fn get_mut(&mut self, part: ProfilePart) -> &mut PartState {
        match part {
            ProfilePart::Nickname => &mut self.nickname,
            ProfilePart::Tagline => &mut self.tagline,
            ProfilePart::Links => &mut self.links,
            ProfilePart::Photo | ProfilePart::RemovePhoto => &mut self.photo,
        }
    }
}

/// What the tab holds for the chosen server; started afresh when the
/// server changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MyProfile {
    /// Ticket of the last `fetch_profile`: an older answer is ignored.
    pub(crate) ticket: u64,
    /// Parts the server enables, copied from its state at each of its
    /// events (F305): what is disabled is neither shown nor sent.
    pub(crate) features: ProfileFeatures,
    /// My profile as read; nothing is changed before it is.
    pub(crate) reading: Reading,
    pub(crate) nickname: FieldText,
    pub(crate) tagline: FieldText,
    /// Address or account name being typed (F294).
    pub(crate) handle: FieldText,
    /// Site of the link being typed.
    pub(crate) site: LinkSite,
    /// The list of links, as edited.
    pub(crate) links: Vec<ProfileLink>,
    /// The list was edited since it was read or saved.
    pub(crate) links_changes: Changes,
    /// Last typed link refused.
    pub(crate) link_error: Option<LinkRefusal>,
    pub(crate) photo: PhotoStage,
    pub(crate) parts: Parts,
    /// My blocked members and my refusal of direct messages (F335, F339).
    pub(crate) direct: super::direct::DirectPart,
}

impl MyProfile {
    /// Nothing read yet; the nickname is the one the server state holds.
    pub(crate) fn new(
        ticket: u64,
        (nickname, features): (&str, ProfileFeatures),
        revisions: &mut Revisions,
    ) -> Self {
        Self {
            ticket,
            features,
            reading: Reading::Pending,
            nickname: FieldText::written(nickname, revisions),
            tagline: FieldText::written("", revisions),
            handle: FieldText::written("", revisions),
            site: LinkSite::Github,
            links: Vec::new(),
            links_changes: Changes::Untouched,
            link_error: None,
            photo: PhotoStage::Idle,
            parts: Parts::default(),
            direct: super::direct::DirectPart::default(),
        }
    }

    /// My profile read again: what the user has not modified follows it.
    pub(crate) fn loaded(&mut self, profile: Profile, revisions: &mut Revisions) {
        let tagline = profile
            .tagline
            .as_ref()
            .map_or("", |tagline| tagline.as_str());
        if self.tagline.changes() == Changes::Untouched {
            self.tagline.write(tagline, revisions);
        }
        if self.links_changes == Changes::Untouched {
            self.links = profile.links.as_slice().to_vec();
        }
        self.renamed(&profile.nickname, revisions);
        self.reading = Reading::Read(profile);
    }

    /// My profile, once read.
    pub(crate) fn read(&self) -> Option<&Profile> {
        match &self.reading {
            Reading::Read(profile) => Some(profile),
            Reading::Pending | Reading::Failed(_) => None,
        }
    }

    /// My profile, once read, to follow an event or an answer.
    pub(crate) fn read_mut(&mut self) -> Option<&mut Profile> {
        match &mut self.reading {
            Reading::Read(profile) => Some(profile),
            Reading::Pending | Reading::Failed(_) => None,
        }
    }

    /// Is `part` drawn by the tab: my profile read, and the part enabled
    /// by the server (F305)?
    pub(crate) fn shows(&self, part: ProfilePart) -> bool {
        let feature = match part {
            ProfilePart::Nickname => FeatureState::Enabled,
            ProfilePart::Tagline => self.features.taglines,
            ProfilePart::Links => self.features.links,
            ProfilePart::Photo | ProfilePart::RemovePhoto => self.features.photos,
        };
        self.read().is_some() && feature == FeatureState::Enabled
    }

    /// `part` accepted by the server: what was sent is no longer a
    /// modification in progress, unless it was edited again since.
    pub(crate) fn accepted(&mut self, part: ProfilePart) {
        if *self.parts.get_mut(part) != PartState::Saving {
            return;
        }
        match part {
            ProfilePart::Nickname => self.nickname.accept(),
            ProfilePart::Tagline => self.tagline.accept(),
            ProfilePart::Links => self.links_changes = Changes::Untouched,
            ProfilePart::Photo | ProfilePart::RemovePhoto => {}
        }
    }

    /// My nickname changed on the server: the field follows unless it is
    /// being modified.
    pub(crate) fn renamed(&mut self, nickname: &Nickname, revisions: &mut Revisions) {
        if self.nickname.changes() == Changes::Untouched
            && self.nickname.text() != nickname.as_str()
        {
            self.nickname.write(nickname.as_str(), revisions);
        }
    }

    /// Does the server hold a picture of mine?
    pub(crate) fn has_photo(&self) -> bool {
        self.read().is_some_and(|profile| profile.avatar.is_some())
    }
}

/// The "Profile" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfilePage {
    /// Identity export and import (F63), unchanged.
    pub(crate) identity: IdentityPanel,
    /// Connected server whose profile is shown, and what is typed for it;
    /// `None`: no server connected.
    pub(crate) mine: Option<(ServerId, MyProfile)>,
}

impl ProfilePage {
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            identity: IdentityPanel::new(revisions),
            mine: None,
        }
    }

    /// Server shown.
    pub(crate) fn server(&self) -> Option<ServerId> {
        self.mine.as_ref().map(|(server, _)| *server)
    }

    /// Fields the keyboard walks through (F71).
    pub(crate) fn entry(&self) -> ProfileEntry {
        let Some(mine) = self.mine.as_ref().map(|(_, mine)| mine) else {
            return ProfileEntry::IdentityOnly;
        };
        if mine.read().is_none() {
            return ProfileEntry::IdentityOnly;
        }
        use FeatureState::{Disabled, Enabled};
        match (mine.features.taglines, mine.features.links) {
            (Enabled, Enabled) => ProfileEntry::Full,
            (Disabled, Enabled) => ProfileEntry::NoTagline,
            (Enabled, Disabled) => ProfileEntry::NoLinks,
            (Disabled, Disabled) => ProfileEntry::NicknameOnly,
        }
    }

    /// What is typed for `server`, if it is the one shown.
    pub(crate) fn mine_on(&mut self, server: ServerId) -> Option<&mut MyProfile> {
        match &mut self.mine {
            Some((shown, mine)) if *shown == server => Some(mine),
            Some(_) | None => None,
        }
    }

    /// Escape: gives up the confirmation of an import, then the previewed
    /// picture; `false` if there was nothing (the page then closes).
    pub(crate) fn cancel(&mut self) -> bool {
        if self.identity.cancel() {
            return true;
        }
        match self.mine.as_mut().map(|(_, mine)| &mut mine.photo) {
            Some(photo @ PhotoStage::Preview(..)) => {
                *photo = PhotoStage::Idle;
                true
            }
            Some(PhotoStage::Idle | PhotoStage::Preparing(_) | PhotoStage::Refused(_)) | None => {
                false
            }
        }
    }

    /// The text of one of the profile fields changed; a saved state shown
    /// for it goes.
    pub(crate) fn edit(&mut self, field: ProfileField, text: String) {
        if field == ProfileField::IdentityPath {
            self.identity.path.edited(text);
            return;
        }
        // Nothing of my profile is typed before it is read.
        let Some((_, mine)) = self.mine.as_mut().filter(|(_, mine)| mine.read().is_some()) else {
            return;
        };
        match field {
            ProfileField::IdentityPath => {}
            ProfileField::Nickname => {
                mine.nickname.edited(text);
                mine.parts.nickname = PartState::Idle;
            }
            ProfileField::Tagline => {
                mine.tagline.edited(text);
                mine.parts.tagline = PartState::Idle;
            }
            ProfileField::Link => {
                mine.handle.edited(text);
                mine.link_error = None;
            }
        }
    }
}

/// A field of the "Profile" tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileField {
    /// Path of the identity file.
    IdentityPath,
    /// My nickname on the shown server.
    Nickname,
    /// My tagline.
    Tagline,
    /// The link being typed.
    Link,
}

impl ProfileField {
    /// The field of the tab that `field` is, if any.
    pub(crate) fn of(field: Field) -> Option<Self> {
        match field {
            Field::IdentityPath => Some(Self::IdentityPath),
            Field::ProfileNickname => Some(Self::Nickname),
            Field::ProfileTagline => Some(Self::Tagline),
            Field::ProfileLink => Some(Self::Link),
            Field::MemberQuery
            | Field::GroupName
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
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
            | Field::MemberNickname => None,
        }
    }
}

/// Actions of the "Profile" tab.
pub(crate) fn profile_accepts(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::Edit(
            Field::IdentityPath
                | Field::ProfileNickname
                | Field::ProfileTagline
                | Field::ProfileLink,
            _
        ) | Intent::Submit(
            Field::IdentityPath
                | Field::ProfileNickname
                | Field::ProfileTagline
                | Field::ProfileLink
        ) | Intent::PathChosen(_)
            | Intent::ExportIdentity
            | Intent::ImportIdentity
            | Intent::ConfirmImport
            | Intent::Profile(_)
            | Intent::Direct(DirectIntent::Unblock(..))
    )
}
