//! Nickname, tagline and links of the "Profile" tab, saved without a
//! button (F278, F293, F294, F376): the nickname and the tagline on Enter
//! or when the field is left, a link as soon as it is added or removed.
//! A value unchanged sends nothing; a value the client refuses is said
//! next to its field and the value read comes back. A part the server
//! disables is not sent.

use disvoice_protocol::{
    ClientMessage, FeatureState, Nickname, ProfileFeatures, ProfileLink, ProfileLinks,
    ProfileRequest, Tagline, UserId,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::field_text::{Changes, Revisions};
use super::super::super::panels::profile::{MyProfile, PartState, ProfilePart, Value};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{features, profile_page, shown};
use crate::i18n::{ProfileLabel, ServersLabel, Translated};
use crate::profile::{add_link, parse_link};
use crate::servers::ServerId;

/// What a typed nickname or tagline asks, compared with the value on its
/// way, or else the one read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    /// The same, once trimmed: nothing is sent.
    Same,
    /// Refused by the client, and why.
    Refused(Translated),
    /// To send.
    Send(Value),
}

/// The nickname typed, compared with `base` (F278, F376): trimmed; a
/// change of case alone is a change.
pub(super) fn nickname_change(typed: &str, base: &str) -> Change {
    let typed = typed.trim();
    if typed == base {
        return Change::Same;
    }
    match Nickname::new(typed) {
        Ok(nickname) => Change::Send(Value::Nickname(nickname)),
        Err(_) => Change::Refused(Translated::new(|lang| {
            ServersLabel::NicknameInvalid.text(lang).to_owned()
        })),
    }
}

/// The tagline typed, compared with `base` (F293, F376): trimmed; one of
/// only spaces removes it.
pub(super) fn tagline_change(typed: &str, base: &str) -> Change {
    let typed = typed.trim();
    if typed == base {
        return Change::Same;
    }
    let tagline = match typed {
        "" => None,
        text => match Tagline::new(text) {
            Ok(tagline) => Some(tagline),
            Err(_) => return Change::Refused(label(ProfileLabel::TaglineInvalid)),
        },
    };
    Change::Send(Value::Tagline(tagline))
}

/// The change typed in the field of `part`, the nickname or the tagline,
/// once my profile is read.
pub(super) fn typed_change(mine: &MyProfile, part: ProfilePart) -> Option<Change> {
    let read = mine.read()?;
    let sent = mine.sent.get(part);
    match part {
        ProfilePart::Nickname => {
            let base = match sent {
                Some(Value::Nickname(nickname)) => nickname.as_str(),
                Some(Value::Tagline(_) | Value::Links(_)) | None => read.nickname.as_str(),
            };
            Some(nickname_change(mine.nickname.text(), base))
        }
        ProfilePart::Tagline => {
            let base = match sent {
                Some(Value::Tagline(tagline)) => tagline.as_ref(),
                Some(Value::Nickname(_) | Value::Links(_)) | None => read.tagline.as_ref(),
            };
            let base = base.map_or("", Tagline::as_str);
            Some(tagline_change(mine.tagline.text(), base))
        }
        ProfilePart::Links | ProfilePart::Photo | ProfilePart::RemovePhoto => None,
    }
}

impl AppModel {
    /// Enter in the nickname field, or the field left (F278, F376).
    pub(super) fn save_nickname(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.save_typed(ProfilePart::Nickname, states, |_| FeatureState::Enabled)
    }

    /// Enter in the tagline field, or the field left (F293, F376).
    pub(super) fn save_tagline(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.save_typed(ProfilePart::Tagline, states, |features| features.taglines)
    }

    /// Saves the nickname or the tagline: one request at a time, what is
    /// saved meanwhile sent at the answer; a refusal of the client said
    /// next to its field with the value read back in it.
    fn save_typed(
        &mut self,
        part: ProfilePart,
        states: &dyn ServerStates,
        feature: impl Fn(ProfileFeatures) -> FeatureState,
    ) -> Vec<Command> {
        let Some(Editing {
            server,
            me,
            mine,
            revisions,
        }) = self.editing(states, feature)
        else {
            return Vec::new();
        };
        if mine.sent.again(part) {
            return Vec::new();
        }
        match typed_change(mine, part) {
            None => Vec::new(),
            Some(Change::Same) => {
                // Spaces typed around: the value read comes back as is.
                if field_changes(mine, part) == Changes::Modified {
                    mine.refused(part, revisions);
                }
                Vec::new()
            }
            Some(Change::Refused(why)) => {
                mine.refused(part, revisions);
                *mine.parts.get_mut(part) = PartState::Failed(why);
                Vec::new()
            }
            Some(Change::Send(value)) => {
                trim_field(mine, part, revisions);
                vec![send(server, me, mine, value)]
            }
        }
    }

    /// "Add" of a link: a site of the list and an account name, nothing
    /// else (F294); the list is sent at once (F376), the typed text goes.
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
                self.save_links(states)
            }
            Err(refusal) => {
                mine.link_error = Some(refusal);
                Vec::new()
            }
        }
    }

    /// This link of my profile on `server` goes: the list is sent at once
    /// (F376). Already gone, nothing to do (F569).
    pub(super) fn remove_link(
        &mut self,
        server: ServerId,
        link: &ProfileLink,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(editing) = self.editing(states, |features| features.links) else {
            return Vec::new();
        };
        let mine = editing.mine;
        let before = mine.links.len();
        if editing.server == server {
            mine.links.retain(|kept| kept != link);
        }
        if mine.links.len() == before {
            return Vec::new();
        }
        mine.links_changes = Changes::Modified;
        self.save_links(states)
    }

    /// Sends the list of links as edited (F294), once the list on its
    /// way is answered.
    fn save_links(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Editing {
            server,
            me,
            mine,
            revisions,
        }) = self.editing(states, |features| features.links)
        else {
            return Vec::new();
        };
        if mine.sent.again(ProfilePart::Links) {
            return Vec::new();
        }
        // The list was built under the rules of `ProfileLinks`.
        let Ok(links) = ProfileLinks::new(mine.links.clone()) else {
            mine.refused(ProfilePart::Links, revisions);
            mine.parts.links = PartState::Failed(label(ProfileLabel::TooManyLinks));
            return Vec::new();
        };
        vec![send(server, me, mine, Value::Links(links))]
    }

    /// Saves `part` again, after the answer of what was on its way.
    pub(super) fn save_again(
        &mut self,
        part: ProfilePart,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match part {
            ProfilePart::Nickname => self.save_nickname(states),
            ProfilePart::Tagline => self.save_tagline(states),
            ProfilePart::Links => self.save_links(states),
            ProfilePart::Photo | ProfilePart::RemovePhoto => Vec::new(),
        }
    }

    /// Server shown and my identity on it, if my profile is read there,
    /// the part chosen by `part` enabled and the server still connected.
    pub(super) fn editable(
        &mut self,
        states: &dyn ServerStates,
        part: impl Fn(ProfileFeatures) -> FeatureState,
    ) -> Option<(ServerId, UserId)> {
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
    pub(super) me: UserId,
    /// What is typed for it.
    pub(super) mine: &'a mut MyProfile,
    /// Revisions of the typed fields.
    pub(super) revisions: &'a mut Revisions,
}

/// Is the field of `part` modified?
fn field_changes(mine: &MyProfile, part: ProfilePart) -> Changes {
    match part {
        ProfilePart::Nickname => mine.nickname.changes(),
        ProfilePart::Tagline => mine.tagline.changes(),
        ProfilePart::Links | ProfilePart::Photo | ProfilePart::RemovePhoto => Changes::Untouched,
    }
}

/// The field of `part` shown trimmed, as sent; still modified until the
/// `ack`.
fn trim_field(mine: &mut MyProfile, part: ProfilePart, revisions: &mut Revisions) {
    let field = match part {
        ProfilePart::Nickname => &mut mine.nickname,
        ProfilePart::Tagline => &mut mine.tagline,
        ProfilePart::Links | ProfilePart::Photo | ProfilePart::RemovePhoto => return,
    };
    let trimmed = field.text().trim().to_owned();
    if trimmed != field.text() {
        field.write(&trimmed, revisions);
        field.edited(trimmed);
    }
}

/// A refusal of the client, in the words of the profile.
fn label(label: ProfileLabel) -> Translated {
    Translated::new(move |lang| label.text(lang).to_owned())
}

/// Sends `value`, on its way until its answer; accepted at the `ack`
/// only.
fn send(server: ServerId, me: UserId, mine: &mut MyProfile, value: Value) -> Command {
    let part = value.part();
    let request = value.request(me);
    *mine.parts.get_mut(part) = PartState::Saving;
    mine.sent.send(value);
    save(server, request, part)
}

/// Request saving a part, its `ack` awaited.
pub(super) fn save(server: ServerId, request: ProfileRequest, part: ProfilePart) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Profile(request),
        purpose: Purpose::Profile(part),
    }
}
