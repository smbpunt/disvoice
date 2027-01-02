//! The member picker (F318, F321, F331): opened by "+" for a direct
//! message or a new group, or by "Add" of a group's manager. It shows
//! first the members online I see, and a search by nickname finds the
//! others (25 at most, the server's answer). One member ticked opens our
//! direct message; several create a group; a tenth is refused. A member
//! the server says I cannot write to is not ticked (F332, F339); without
//! groups, one member at most (F340). The pure rules come first, then the
//! model's side.

use disvoice_protocol::{
    AvatarId, ChannelId, ClientMessage, ConversationKind, DirectAvailability, DirectEvent,
    DirectRequest, GroupInvitees, MAX_CONVERSATION_PARTICIPANTS, MemberMatch, MemberQuery,
    Nickname, ServerMessage, UserId,
};

use super::super::command::{Asked, Command, Purpose};
use super::super::field_text::{Changes, FieldText};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// What the picker is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickFor {
    /// "+": a direct message, or a new group.
    New,
    /// "Add" of this group's manager.
    Add(ChannelId),
}

/// A member the picker can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) user: UserId,
    pub(crate) nickname: Nickname,
    pub(crate) avatar: Option<AvatarId>,
    /// Can I write to them, as the search said; `None` for an online
    /// member, whom the server will judge.
    pub(crate) direct: Option<DirectAvailability>,
}

impl Candidate {
    /// Can this member be ticked? Not when the server said they refuse
    /// direct messages or are banned.
    pub(crate) fn tickable(&self) -> bool {
        match self.direct {
            None | Some(DirectAvailability::Available) => true,
            Some(
                DirectAvailability::Refused
                | DirectAvailability::Banned
                | DirectAvailability::Unknown,
            ) => false,
        }
    }
}

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// No search: the members online I see.
    Online,
    /// A search on its way.
    Searching,
    /// The members the server found.
    Matches(Vec<MemberMatch>),
    /// The search failed.
    Failed(RequestError),
}

/// What a tick did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Picked {
    Ticked,
    Unticked,
    /// One more would be too many (F318).
    Full,
    /// The server said I cannot write to them (F332, F339).
    Closed,
}

/// The open picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberPicker {
    pub(crate) server: ServerId,
    pub(crate) purpose: PickFor,
    pub(crate) query: FieldText,
    pub(crate) found: Found,
    /// Ticket of the last search: an older answer is ignored.
    ticket: u64,
    /// The members ticked, in the order of the ticks.
    pub(crate) chosen: Vec<Candidate>,
    /// The last tick was refused: a group would be too large.
    pub(crate) full: bool,
}

/// Ticks `candidate`, or unticks it, while `room` members at most may be
/// ticked.
pub(crate) fn pick(chosen: &mut Vec<Candidate>, candidate: Candidate, room: usize) -> Picked {
    if let Some(index) = chosen.iter().position(|known| known.user == candidate.user) {
        chosen.remove(index);
        return Picked::Unticked;
    }
    if !candidate.tickable() {
        return Picked::Closed;
    }
    if chosen.len() >= room {
        return Picked::Full;
    }
    chosen.push(candidate);
    Picked::Ticked
}

impl MemberPicker {
    /// How many members may be ticked: 9 others for a new group, one
    /// when the server disables groups (F340), the places left for an
    /// addition.
    pub(crate) fn room(&self, state: &ServerState) -> usize {
        let groups = state.serves(ConversationKind::Group);
        let taken = match self.purpose {
            // Only a direct message: one other member (F340).
            PickFor::New if !groups => MAX_CONVERSATION_PARTICIPANTS - 1,
            PickFor::New => 1,
            PickFor::Add(channel) => state
                .conversations()
                .get(channel)
                .map_or(MAX_CONVERSATION_PARTICIPANTS, |group| {
                    group.participants().len()
                }),
        };
        MAX_CONVERSATION_PARTICIPANTS.saturating_sub(taken)
    }

    /// The members the list shows: never me, nor a participant of the
    /// group to add to; online ones by nickname before any search.
    pub(crate) fn candidates(&self, state: &ServerState) -> Vec<Candidate> {
        let me = state.user_id();
        let inside = |user: UserId| match self.purpose {
            PickFor::New => false,
            PickFor::Add(channel) => state
                .conversations()
                .get(channel)
                .is_some_and(|group| group.participant(user).is_some()),
        };
        let mut shown: Vec<Candidate> = match &self.found {
            Found::Online => {
                let mut online: Vec<Candidate> = state
                    .users()
                    .iter()
                    .map(|user| Candidate {
                        user: user.user_id,
                        nickname: user.nickname.clone(),
                        avatar: user.avatar.clone(),
                        direct: None,
                    })
                    .collect();
                online.sort_by_key(|candidate| candidate.nickname.as_str().to_lowercase());
                online
            }
            Found::Searching | Found::Failed(_) => Vec::new(),
            Found::Matches(found) => found
                .iter()
                .map(|found| Candidate {
                    user: found.user_id,
                    nickname: found.nickname.clone(),
                    avatar: found.avatar.clone(),
                    direct: Some(found.direct),
                })
                .collect(),
        };
        shown.retain(|candidate| candidate.user != me && !inside(candidate.user));
        // Those ticked and no longer in the list stay in sight, first.
        let mut hidden: Vec<Candidate> = self
            .chosen
            .iter()
            .filter(|chosen| !shown.iter().any(|candidate| candidate.user == chosen.user))
            .cloned()
            .collect();
        hidden.append(&mut shown);
        hidden
    }

    /// Is this member ticked?
    pub(crate) fn ticked(&self, user: UserId) -> bool {
        self.chosen.iter().any(|known| known.user == user)
    }

    /// Something ticked or typed: an outside click keeps the picker.
    pub(crate) fn changes(&self) -> Changes {
        Changes::when(!self.chosen.is_empty()).or(self.query.changes())
    }
}

impl AppModel {
    /// "+" or "Add": the picker opens on the displayed server.
    pub(super) fn open_member_picker(&mut self, purpose: PickFor, states: &dyn ServerStates) {
        let Some(server) = self.selected() else {
            return;
        };
        if !self.connected(states).contains(&server) {
            return;
        }
        // Nothing to open where the server disables it (F340).
        let kind = match purpose {
            PickFor::New => ConversationKind::Direct,
            PickFor::Add(_) => ConversationKind::Group,
        };
        if !states.state(server).is_some_and(|state| state.serves(kind)) {
            return;
        }
        // Nor for whoever does not see the members (F603).
        let allowed = states.state(server).is_some_and(|state| match purpose {
            PickFor::New => state.may(ServerRight::SeeMembers),
            PickFor::Add(channel) => state.manages(channel),
        });
        if !allowed {
            return;
        }
        self.panel = Some(Panel::Group(Box::new(MemberPicker {
            server,
            purpose,
            query: FieldText::written("", &mut self.revisions),
            found: Found::Online,
            ticket: 0,
            chosen: Vec::new(),
            full: false,
        })));
    }

    /// The open picker.
    pub(crate) fn picker(&self) -> Option<&MemberPicker> {
        match &self.panel {
            Some(Panel::Group(picker)) => Some(picker),
            Some(
                Panel::Settings(_)
                | Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Music(_),
            )
            | None => None,
        }
    }

    fn picker_mut(&mut self) -> Option<&mut MemberPicker> {
        match &mut self.panel {
            Some(Panel::Group(picker)) => Some(picker),
            Some(
                Panel::Settings(_)
                | Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Music(_),
            )
            | None => None,
        }
    }

    /// The nickname searched changed: a search is asked, or the online
    /// members come back when it is empty (F321).
    pub(super) fn picker_typed(&mut self, text: String) -> Vec<Command> {
        let ticket = self.revisions.next();
        let Some(picker) = self.picker_mut() else {
            return Vec::new();
        };
        picker.query.edited(text);
        picker.ticket = ticket;
        let Ok(query) = MemberQuery::new(picker.query.text().trim()) else {
            picker.found = Found::Online;
            return Vec::new();
        };
        picker.found = Found::Searching;
        vec![Command::Ask {
            server: picker.server,
            message: ClientMessage::Direct(DirectRequest::SearchMembers { query }),
            asked: Asked::Members(ticket),
        }]
    }

    /// Answer of a search: shown if it is the last one asked.
    pub(super) fn members_found(
        &mut self,
        ticket: u64,
        result: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        let Some(picker) = self.picker_mut().filter(|picker| picker.ticket == ticket) else {
            return Vec::new();
        };
        picker.found = match result {
            Ok(ServerMessage::Direct(DirectEvent::Members { members, .. })) => {
                Found::Matches(members.as_slice().to_vec())
            }
            Ok(other) => {
                tracing::debug!("unexpected answer to search_members: {other:?}");
                Found::Matches(Vec::new())
            }
            Err(error) => Found::Failed(error),
        };
        Vec::new()
    }

    /// A member ticked or unticked; a tick beyond the room is refused
    /// and said (F318).
    pub(super) fn picker_pick(&mut self, user: UserId, states: &dyn ServerStates) {
        let Some(picker) = self.picker() else {
            return;
        };
        let Some(state) = states.state(picker.server) else {
            return;
        };
        let room = picker.room(state);
        // Without groups, a second member is no group too large: no text.
        let groups = state.serves(ConversationKind::Group);
        let Some(candidate) = picker
            .candidates(state)
            .into_iter()
            .chain(picker.chosen.iter().cloned())
            .find(|candidate| candidate.user == user)
        else {
            return;
        };
        if let Some(picker) = self.picker_mut() {
            picker.full = pick(&mut picker.chosen, candidate, room) == Picked::Full && groups;
        }
    }

    /// Validates the picker; it closes, the answer shows the conversation
    /// or the banner says the refusal.
    pub(super) fn picker_confirmed(&mut self) -> Vec<Command> {
        let Some(picker) = self.picker() else {
            return Vec::new();
        };
        let server = picker.server;
        let users: Vec<UserId> = picker.chosen.iter().map(|chosen| chosen.user).collect();
        let commands = match (picker.purpose, users.as_slice()) {
            (_, []) => return Vec::new(),
            (PickFor::New, [user]) => vec![Command::Ask {
                server,
                message: ClientMessage::Direct(DirectRequest::OpenDirect { user_id: *user }),
                asked: Asked::OpenDirect,
            }],
            (PickFor::New, _) => {
                let Ok(user_ids) = GroupInvitees::new(users) else {
                    return Vec::new();
                };
                vec![Command::Ask {
                    server,
                    message: ClientMessage::Direct(DirectRequest::CreateGroup {
                        user_ids,
                        name: None,
                    }),
                    asked: Asked::CreateGroup,
                }]
            }
            (PickFor::Add(channel), users) => users
                .iter()
                .map(|user| Command::Request {
                    server,
                    message: ClientMessage::Direct(DirectRequest::AddParticipant {
                        channel_id: channel,
                        user_id: *user,
                    }),
                    purpose: Purpose::Group,
                })
                .collect(),
        };
        self.close_panel();
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: u64) -> Candidate {
        Candidate {
            user: UserId::new(id).unwrap(),
            nickname: Nickname::new(format!("m{id}")).unwrap(),
            avatar: None,
            direct: None,
        }
    }

    /// F318: nine members ticked at most for a new group, the tenth
    /// refused; unticking makes room again.
    #[test]
    fn nine_members_at_most_then_the_tenth_is_refused() {
        let mut chosen = Vec::new();
        for id in 1..=9 {
            assert_eq!(pick(&mut chosen, member(id), 9), Picked::Ticked);
        }
        assert_eq!(pick(&mut chosen, member(10), 9), Picked::Full);
        assert_eq!(chosen.len(), 9);
        assert_eq!(pick(&mut chosen, member(3), 9), Picked::Unticked);
        assert_eq!(pick(&mut chosen, member(10), 9), Picked::Ticked);
    }
}
