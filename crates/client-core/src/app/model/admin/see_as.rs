//! « Voir comme » (F610): opened by an eye, it follows the server while it is
//! shown, and closes once what it shows is gone or no longer for me. The rules
//! of its requests are those of [`SeeAs`].

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AccessSubject, ChannelId, ChannelInfo, ClientMessage, DirectEvent, ProfileEvent, ServerMessage,
    SettingsEvent, UserId,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::intent::AdminSeeAsIntent;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::{AdminPanel, SeeAs};
use super::super::AppModel;
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;
use crate::state::roles::Nature;

/// The channels in the order of the list: outside any category first.
pub(crate) fn channels_in_order(state: &ServerState) -> impl Iterator<Item = &ChannelInfo> {
    let categories = state.categories().iter().map(|category| Some(category.id));
    std::iter::once(None)
        .chain(categories)
        .flat_map(|category| {
            let channels = state.channels().iter();
            channels.filter(move |channel| channel.category_id == category)
        })
}

/// An eye, or a choice on the page.
pub(super) fn act(panel: &mut AdminPanel, action: AdminSeeAsIntent, state: &ServerState) {
    if !state.may(ServerRight::Administer) {
        return;
    }
    let open = panel.see_as.as_ref();
    let chosen = match action {
        AdminSeeAsIntent::Close => {
            panel.see_as = None;
            return;
        }
        AdminSeeAsIntent::Channel(channel) => {
            let subject = open.map(SeeAs::subject).or_else(|| everybody(state));
            subject.map(|subject| (channel, subject))
        }
        AdminSeeAsIntent::Subject(subject) => {
            let first = || channels_in_order(state).next().map(|channel| channel.id);
            let channel = open.map(SeeAs::channel).or_else(first);
            channel.map(|channel| (channel, subject))
        }
    };
    let Some((channel, subject)) = chosen else {
        return;
    };
    let name = match subject {
        AccessSubject::Member { user_id } => Some(user_id).zip(name_of(panel, user_id, state)),
        AccessSubject::Role { .. } => None,
    };
    let see_as = panel.see_as.get_or_insert(SeeAs::new(channel, subject));
    see_as.choose(channel, subject);
    if let Some((user, name)) = name {
        see_as.names(user, name);
    }
}

fn everybody(state: &ServerState) -> Option<AccessSubject> {
    let role_id = state.roles().of(Nature::Everyone).next()?.id;
    Some(AccessSubject::Role { role_id })
}

/// The name of a member connected, or with a row in the "Members" tab.
fn name_of(panel: &AdminPanel, user: UserId, state: &ServerState) -> Option<String> {
    let online = state.online_user(user);
    online
        .map(|online| online.nickname.to_string())
        .or_else(|| panel.members.nickname_of(user, state))
}

/// Are the channel and the role still there?
fn exists(channel: ChannelId, subject: AccessSubject, state: &ServerState) -> bool {
    let subject = match subject {
        AccessSubject::Role { role_id } => state.roles().get(role_id).is_some(),
        // A member does not disappear.
        AccessSubject::Member { .. } => true,
    };
    subject && state.channel(channel).is_some()
}

impl AppModel {
    /// After an event: back to the list once the page shows what is gone, or is
    /// no longer for me.
    pub(super) fn close_see_as(&mut self, state: &ServerState) {
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return;
        };
        let stays = |shown: &mut SeeAs| {
            state.may(ServerRight::Administer) && exists(shown.channel(), shown.subject(), state)
        };
        if panel.see_as.take_if(|shown| !stays(shown)).is_some() {
            // One of its dropdowns may be open.
            self.select.close();
        }
    }

    /// After an action, an event, an answer or a wait: what the page has to ask
    /// for.
    pub(super) fn settle_see_as(&mut self) -> Vec<Command> {
        if self.admin_page_waits() {
            return Vec::new();
        }
        let now = self.storage.clock.now();
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        let server = panel.server;
        let revisions = &mut self.revisions;
        let see_as = panel.see_as.as_mut();
        let asked = see_as.and_then(|see_as| see_as.next(now, || revisions.next()));
        let asked = asked.map(|(ticket, request)| Command::Request {
            server,
            message: ClientMessage::Settings(request),
            purpose: Purpose::SeeAs(ticket),
        });
        asked.into_iter().collect()
    }

    /// The server explained nothing, for this reason. What it explains comes as
    /// an event.
    pub(in super::super) fn access_refused(
        &mut self,
        server: ServerId,
        ticket: u64,
        error: RequestError,
    ) -> Vec<Command> {
        let now = self.storage.clock.now();
        if let Some(see_as) = self.see_as_of(server) {
            see_as.refused(ticket, error, now);
        }
        self.settle_see_as()
    }

    /// Time left before the page asks again.
    pub(super) fn see_as_due_in(&self) -> Option<Duration> {
        let Some(Panel::Admin(panel)) = &self.panel else {
            return None;
        };
        let see_as = panel.see_as.as_ref()?;
        see_as.due_in(self.storage.clock.now())
    }

    /// The answer of the server, and what may change it.
    pub(in super::super) fn see_as_event(&mut self, event: &ServerEvent) {
        let now = self.storage.clock.now();
        let Some(see_as) = self.see_as_of(event.server) else {
            return;
        };
        match &event.kind {
            ServerEventKind::Synchronized => see_as.connected(),
            ServerEventKind::Message(message) => follow(see_as, message, now),
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => {}
        }
    }

    fn see_as_of(&mut self, server: ServerId) -> Option<&mut SeeAs> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => panel.see_as.as_mut(),
            Some(_) | None => None,
        }
    }
}

/// The answer; then what may make another one of it: the lists, the roles, the
/// place of the channels, the switch of the videos, and who was moved into a
/// voice channel.
fn follow(see_as: &mut SeeAs, message: &ServerMessage, now: Instant) {
    if let ServerMessage::Settings(SettingsEvent::AccessExplained {
        channel_id,
        subject,
        actions,
    }) = message
    {
        see_as.explained((*channel_id, *subject), actions, now);
    }
    let moved = matches!(
        message,
        ServerMessage::Settings(SettingsEvent::SettingsChanged)
            | ServerMessage::Roles(_)
            | ServerMessage::LayoutChanged { .. }
            | ServerMessage::ViewRefreshed { .. }
            | ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { .. })
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::VoiceMoved { .. }
    );
    if moved {
        see_as.moved();
    }
    if let ServerMessage::Profile(ProfileEvent::NicknameChanged { user_id, nickname }) = message {
        see_as.renamed(*user_id, nickname);
    }
}
