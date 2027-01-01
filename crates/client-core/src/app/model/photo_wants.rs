//! The members whose avatar is on screen (F300), with their picture, in
//! the order they are fetched within the budget: me on every connected
//! server (top bar, bottom panel, "Profile" tab), the member of the open
//! card, the rows of the "Members" tab of the administration (F585), then on
//! the displayed server the voice participants of its rooms, the authors of
//! the rows the thread drew (the latest first) and of the [`MARGIN`] rows on
//! each side, the other participants of my direct messages (F323), then the
//! members column in its order; on the home screen, the voice participants of
//! every server, the authors of "Talking about you" and the members shown in
//! "Amis en ligne" (F372). Only the servers online and whose pictures are
//! enabled count. The pass reads at most the rows near the visible zone,
//! whatever the length of the thread.

use std::collections::BTreeSet;

use disvoice_protocol::{AvatarId, ChannelId, ChannelKind, ChatMessage, MessageId};

use super::super::panels::admin::MembersPanel;
use super::super::states::ServerStates;
use super::photos::photos_enabled;
use super::replies::last_unread_notice;
use super::{AppModel, Screen};
use crate::files::photos::Member;
use crate::files::thumbnails::Place;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Rows read on each side of those the thread drew.
const MARGIN: usize = 10;
/// Rows read before the thread said what it drew: those of the bottom.
const OPENING_ROWS: usize = 20;

/// The rows the thread drew in its last draw (F300), as for its pictures
/// (F240).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DrawnRows {
    place: Option<Place>,
    /// Sorted.
    rows: Vec<MessageId>,
    /// Changes at each new set of rows.
    revision: u64,
}

/// What the members wanted are read from, besides the server events
/// (which change the states) and the arrivals and failures (which the
/// store notes): the same inputs, the same members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhotoInputs {
    servers: Vec<ServerId>,
    screen: Screen,
    channel: Option<ChannelId>,
    card: Option<(Member, Option<AvatarId>)>,
    rows: u64,
    /// Rows of the "Members" tab of the administration.
    members: Option<(ServerId, u64)>,
    /// Servers unfolded by « Voir tout » (F375).
    friends: BTreeSet<ServerId>,
}

/// Members shown, with their picture, in order.
struct Wants<'a>(Vec<(Member, &'a AvatarId)>);

impl<'a> Wants<'a> {
    /// `user` of `server`, if they have a picture: the online list's,
    /// otherwise `fallback`.
    fn push(
        &mut self,
        state: &'a ServerState,
        (server, user): Member,
        fallback: Option<&'a AvatarId>,
    ) {
        let avatar = match state.online_user(user) {
            Some(known) => known.avatar.as_ref(),
            None => fallback,
        };
        if let Some(avatar) = avatar {
            self.0.push(((server, user), avatar));
        }
    }

    fn author(&mut self, state: &'a ServerState, server: ServerId, message: &'a ChatMessage) {
        let member = (server, message.author_id);
        self.push(state, member, message.author_avatar.as_ref());
    }
}

impl AppModel {
    /// The thread of `channel` drew these rows (F300); ignored if another
    /// channel is displayed since.
    pub(crate) fn rows_drawn(
        &mut self,
        place: Place,
        channel: ChannelId,
        mut rows: Vec<MessageId>,
    ) {
        rows.sort_unstable();
        let drawn = &mut self.files.rows;
        if place.1 != channel || (drawn.place == Some(place) && drawn.rows == rows) {
            return;
        }
        *drawn = DrawnRows {
            place: Some(place),
            rows,
            revision: drawn.revision + 1,
        };
    }

    /// What the members wanted depend on, within a server event.
    pub(super) fn photo_inputs(&self, states: &dyn ServerStates) -> PhotoInputs {
        let servers = self
            .slots
            .iter()
            .filter(|slot| slot.is_online() && states.files_open(slot.id))
            .map(|slot| slot.id)
            .collect();
        let shown = match self.screen {
            Screen::Server(server) => self.slot(server).and_then(|slot| slot.channel),
            Screen::Home | Screen::Servers => None,
        };
        PhotoInputs {
            servers,
            screen: self.screen,
            channel: shown,
            card: self
                .card()
                .map(|card| ((card.server, card.user), card.read_avatar().cloned())),
            rows: self.files.rows.revision,
            members: self
                .members_tab_shown()
                .map(|(server, members)| (server, members.lists.revision())),
            friends: self.friends.expanded.clone(),
        }
    }

    /// The members whose avatar is on screen, with their picture, the
    /// most important first.
    pub(super) fn photo_wants<'a>(
        &'a self,
        states: &'a dyn ServerStates,
    ) -> Vec<(Member, &'a AvatarId)> {
        let servers: Vec<(ServerId, &ServerState)> = self
            .slots
            .iter()
            .filter(|slot| slot.is_online())
            .filter_map(|slot| Some((slot.id, states.state(slot.id)?)))
            .filter(|(_, state)| photos_enabled(state))
            .collect();
        let mut wants = Wants(Vec::new());
        for (server, state) in &servers {
            wants.push(state, (*server, state.user_id()), None);
        }
        if let Some(card) = self.card()
            && let Some((_, state)) = servers.iter().find(|(server, _)| *server == card.server)
        {
            wants.push(state, (card.server, card.user), card.read_avatar());
        }
        if let Some((shown, members)) = self.members_tab_shown()
            && let Some((_, state)) = servers.iter().find(|(server, _)| *server == shown)
        {
            tab_wants(&mut wants, shown, state, members);
        }
        match self.screen {
            Screen::Server(shown) => {
                if let Some((_, state)) = servers.iter().find(|(server, _)| *server == shown) {
                    self.server_wants(&mut wants, shown, state);
                }
            }
            Screen::Home => {
                for (server, state) in &servers {
                    voice_wants(&mut wants, *server, state);
                }
                for (server, state) in &servers {
                    self.mention_wants(&mut wants, *server, state);
                }
                for (server, state) in &servers {
                    for friend in self.shown_friends(*server, state).0 {
                        wants.push(state, (*server, friend.user.user_id), None);
                    }
                }
            }
            Screen::Servers => {}
        }
        wants.0
    }

    /// The displayed server: voice participants, the rows near the
    /// visible zone of the thread, then the members column.
    fn server_wants<'a>(&self, wants: &mut Wants<'a>, server: ServerId, state: &'a ServerState) {
        voice_wants(wants, server, state);
        if let Some(channel) = self.slot(server).and_then(|slot| slot.channel) {
            let drawn = &self.files.rows;
            let rows = if drawn.place == Some((server, channel)) {
                drawn.rows.as_slice()
            } else {
                &[]
            };
            for message in state.rows_near(channel, rows, (MARGIN, OPENING_ROWS)) {
                wants.author(state, server, message);
            }
        }
        let me = state.user_id();
        for participant in state
            .conversations()
            .list()
            .iter()
            .flat_map(|conversation| conversation.participants())
            .filter(|participant| participant.user_id != me)
        {
            wants.push(
                state,
                (server, participant.user_id),
                participant.avatar.as_ref(),
            );
        }
        for member in state.column() {
            if let Some(avatar) = &member.avatar {
                wants.0.push(((server, member.user_id), avatar));
            }
        }
    }

    /// The authors of the last messages that mention me, on the home
    /// screen (F170), those of my direct messages included (F324).
    fn mention_wants<'a>(&self, wants: &mut Wants<'a>, server: ServerId, state: &'a ServerState) {
        let notice = self.notifications.prefs.replies;
        let channels = state.channels().iter().map(|channel| channel.id);
        let conversations = state.conversations().list().iter().map(|known| known.id());
        for place in channels.chain(conversations) {
            if let Some(message) = last_unread_notice(state, place, notice) {
                wants.author(state, server, message);
            }
        }
    }
}

/// The rows of the "Members" tab, in their order: connected, offline, banned.
fn tab_wants<'a>(
    wants: &mut Wants<'a>,
    server: ServerId,
    state: &'a ServerState,
    members: &'a MembersPanel,
) {
    for user in state.column() {
        wants.push(state, (server, user.user_id), None);
    }
    let Some(lists) = members.lists.shown() else {
        return;
    };
    for member in lists.offline.rows().iter().chain(lists.visitors.rows()) {
        wants.push(state, (server, member.user_id), member.avatar.as_ref());
    }
    for member in lists
        .bans
        .rows()
        .iter()
        .filter_map(|ban| ban.member.as_ref())
    {
        wants.push(state, (server, member.user_id), member.avatar.as_ref());
    }
}

/// The participants of every voice room of `server` (F12, F171, F181).
fn voice_wants<'a>(wants: &mut Wants<'a>, server: ServerId, state: &'a ServerState) {
    let rooms = state
        .channels()
        .iter()
        .filter(|channel| matches!(channel.kind, ChannelKind::Voice { .. }));
    for room in rooms {
        for user in state.voice_participants(room.id) {
            wants.push(state, (server, user), None);
        }
    }
}
