//! Nickname, tagline and links typed in the "Profile" tab, checked then
//! sent (F278, F293, F294). A part the server disables is not sent.

use disvoice_protocol::{
    ClientMessage, FeatureState, Nickname, ProfileFeatures, ProfileLinks, ProfileRequest, Tagline,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::field_text::{Changes, Revisions};
use super::super::super::panels::profile::{MyProfile, PartState, ProfilePart};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{features, profile_page, shown};
use crate::i18n::{ProfileLabel, ServersLabel, Translated};
use crate::profile::{add_link, parse_link};
use crate::servers::ServerId;

impl AppModel {
    /// "Save" of the nickname: `set_nickname` of my own (F278).
    pub(super) fn save_nickname(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Editing {
            server, me, mine, ..
        }) = self.editing(states, |_| FeatureState::Enabled)
        else {
            return Vec::new();
        };
        let Ok(nickname) = Nickname::new(mine.nickname.text().trim()) else {
            let reason =
                Translated::new(|lang| ServersLabel::NicknameInvalid.text(lang).to_owned());
            mine.parts.nickname = PartState::Failed(reason);
            return Vec::new();
        };
        // Accepted at the `ack` only: refused, it stays modified.
        mine.parts.nickname = PartState::Saving;
        let request = ProfileRequest::SetNickname {
            user_id: me,
            nickname,
        };
        vec![save(server, request, ProfilePart::Nickname)]
    }

    /// "Save" of the tagline, trimmed: one of only spaces removes it
    /// (F293).
    pub(super) fn save_tagline(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Editing {
            server,
            mine,
            revisions,
            ..
        }) = self.editing(states, |features| features.taglines)
        else {
            return Vec::new();
        };
        let typed = mine.tagline.text().trim().to_owned();
        let tagline = match typed.as_str() {
            "" => None,
            text => match Tagline::new(text) {
                Ok(tagline) => Some(tagline),
                Err(_) => {
                    mine.parts.tagline = failed(ProfileLabel::TaglineInvalid);
                    return Vec::new();
                }
            },
        };
        // Shown trimmed, still modified until the `ack`.
        mine.tagline.write(&typed, revisions);
        mine.tagline.edited(typed);
        mine.parts.tagline = PartState::Saving;
        let request = ProfileRequest::SetTagline { tagline };
        vec![save(server, request, ProfilePart::Tagline)]
    }

    /// "Add" of a link: a site of the list and an account name, nothing
    /// else (F294); the typed text goes once it is in the list.
    pub(super) fn add_link(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Editing {
            mine, revisions, ..
        }) = self.editing(states, |features| features.links)
        else {
            return Vec::new();
        };
        let added =
            parse_link(mine.site, mine.handle.text()).and_then(|link| add_link(&mine.links, link));
        match added {
            Ok(links) => {
                mine.links = links;
                mine.links_changes = Changes::Modified;
                mine.handle.write("", revisions);
                mine.link_error = None;
                mine.parts.links = PartState::Idle;
            }
            Err(refusal) => mine.link_error = Some(refusal),
        }
        Vec::new()
    }

    /// "Remove" of the link at this rank, from the list being edited.
    pub(super) fn remove_link(&mut self, rank: usize, states: &dyn ServerStates) -> Vec<Command> {
        if let Some(Editing { mine, .. }) = self.editing(states, |features| features.links)
            && rank < mine.links.len()
        {
            mine.links.remove(rank);
            mine.links_changes = Changes::Modified;
            mine.parts.links = PartState::Idle;
        }
        Vec::new()
    }

    /// "Save" of the list of links (F294).
    pub(super) fn save_links(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Editing { server, mine, .. }) = self.editing(states, |features| features.links)
        else {
            return Vec::new();
        };
        // The list was built under the rules of `ProfileLinks`.
        let Ok(links) = ProfileLinks::new(mine.links.clone()) else {
            mine.parts.links = failed(ProfileLabel::TooManyLinks);
            return Vec::new();
        };
        // Still modified until the `ack`.
        mine.parts.links = PartState::Saving;
        vec![save(
            server,
            ProfileRequest::SetLinks { links },
            ProfilePart::Links,
        )]
    }

    /// Server shown and my identity on it, if my profile is read there,
    /// the part chosen by `part` enabled and the server still connected.
    pub(super) fn editable(
        &mut self,
        states: &dyn ServerStates,
        part: impl Fn(ProfileFeatures) -> FeatureState,
    ) -> Option<(ServerId, disvoice_protocol::UserId)> {
        let page = profile_page(&mut self.panel)?;
        let server = page.server()?;
        // Nothing is saved before my profile is read (it would be
        // overwritten with an empty form).
        page.mine_on(server)?.read()?;
        let online = self.slot(server).is_some_and(super::super::Slot::is_online);
        let enabled = part(features(states, server)?) == FeatureState::Enabled;
        let me = states.state(server)?.user_id();
        (online && enabled).then_some((server, me))
    }

    /// `editable`, with what is typed for that server.
    pub(super) fn editing(
        &mut self,
        states: &dyn ServerStates,
        part: impl Fn(ProfileFeatures) -> FeatureState,
    ) -> Option<Editing<'_>> {
        let (server, me) = self.editable(states, part)?;
        Some(Editing {
            server,
            me,
            mine: shown(&mut self.panel, server)?,
            revisions: &mut self.revisions,
        })
    }
}

/// A part of my profile that can be changed now.
pub(super) struct Editing<'a> {
    /// Server shown.
    pub(super) server: ServerId,
    /// My identifier there.
    pub(super) me: disvoice_protocol::UserId,
    /// What is typed for it.
    pub(super) mine: &'a mut MyProfile,
    /// Revisions of the typed fields.
    pub(super) revisions: &'a mut Revisions,
}

/// A refusal of the client, said in the tab.
fn failed(label: ProfileLabel) -> PartState {
    PartState::Failed(Translated::new(move |lang| label.text(lang).to_owned()))
}

/// Request saving a part, its `ack` awaited.
pub(super) fn save(server: ServerId, request: ProfileRequest, part: ProfilePart) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Profile(request),
        purpose: Purpose::Profile(part),
    }
}
