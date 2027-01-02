//! Notifications in the model (F341 to F349, F354, F360): the settings
//! of the "Notifications" tab and the levels, kept in
//! `notifications.json`; the menu that sets a level; a message received
//! live handed to [`notify::decide`], whose decision becomes a sound and
//! a notification; the authorization the system gives; a click on a
//! notification. Nothing here is sent to a server.

use disvoice_protocol::{ChannelId, ChatMessage, MentionSet};

use super::super::command::{Command, NotifyCommand};
use super::super::home::Counting;
use super::super::intent::{LevelTarget, NotifyIntent};
use super::super::states::ServerStates;
use super::super::view::notification;
use super::{AppModel, MessagePlace};
use crate::desktop::{Authorization, QuietMode};
use crate::notify::{
    self, Author, Calls, Incoming, Level, Levels, NotificationPrefs, PlaceKind, Setting, Settings,
    Sight, Switch, Target,
};
use crate::servers::ServerId;
use crate::state::{PlaceInfo, ServerState};

/// What the model knows of the notifications.
#[derive(Debug, Clone, Default)]
pub(crate) struct NotificationsState {
    /// The settings and the levels, as kept.
    pub(crate) prefs: NotificationPrefs,
    /// What the system last said of its authorization (F348).
    pub(crate) authorization: Authorization,
    /// The "Notifications" menu open, on a server and what it sets.
    pub(crate) menu: Option<(ServerId, LevelTarget)>,
    /// The system's "Do not disturb" mode as last read (F344); `None`
    /// where the client cannot read it (F349).
    pub(crate) quiet: Option<QuietMode>,
}

impl AppModel {
    /// The settings read at launch.
    pub(crate) fn set_notifications(&mut self, prefs: NotificationPrefs) {
        self.notifications.prefs = prefs;
    }

    /// Whether the client can read the system's "Do not disturb" mode,
    /// told at launch (F349).
    pub(crate) fn set_quiet_available(&mut self, available: bool) {
        self.notifications.quiet = available.then_some(QuietMode::Inactive);
    }

    /// Whether the client can read the system's mode (F349).
    pub(crate) fn quiet_available(&self) -> bool {
        self.notifications.quiet.is_some()
    }

    /// Whether the system's mode is worth reading: readable, and its box
    /// ticked (F344).
    pub(crate) fn wants_quiet(&self) -> bool {
        self.quiet_available() && self.notifications.prefs.quiet_sounds == Switch::On
    }

    /// The system's mode, as just read.
    pub(crate) fn quiet_read(&mut self, mode: QuietMode) {
        if self.quiet_available() {
            self.notifications.quiet = Some(mode);
        }
    }

    /// The levels of a server, as they apply.
    pub(crate) fn levels(&self, server: ServerId) -> Levels<'_> {
        let prefs = &self.notifications.prefs;
        match self.slot(server) {
            Some(slot) => prefs.levels(&slot.saved.address.to_string()),
            None => Levels::new(None, prefs.default_level),
        }
    }

    /// How the unreads of a server count (F216, F343).
    pub(crate) fn counting(&self, server: ServerId) -> Counting<'_> {
        Counting {
            replies: self.notifications.prefs.replies,
            levels: self.levels(server),
        }
    }

    /// Level of a place of `state`, inherited or not (F342).
    pub(crate) fn place_level(
        &self,
        server: ServerId,
        state: &ServerState,
        place: ChannelId,
    ) -> Level {
        self.levels(server).place(place, place_kind(state, place))
    }

    /// Actions of the "Notifications" tab and of the menu, and what the
    /// system says.
    pub(super) fn notify_intent(
        &mut self,
        action: NotifyIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let prefs = &mut self.notifications.prefs;
        match action {
            NotifyIntent::ToggleSystem => prefs.system = prefs.system.toggled(),
            NotifyIntent::ToggleEveryone => prefs.everyone = prefs.everyone.toggled(),
            NotifyIntent::TogglePreview => prefs.preview = prefs.preview.toggled(),
            NotifyIntent::ToggleReplies => prefs.replies = prefs.replies.toggled(),
            NotifyIntent::ToggleQuietSounds => {
                prefs.quiet_sounds = prefs.quiet_sounds.toggled();
                // Forgotten either way: unticked it no longer counts,
                // ticked anew it is read again at once.
                self.quiet_read(QuietMode::Inactive);
            }
            NotifyIntent::DefaultLevel(level) => prefs.default_level = level,
            NotifyIntent::OpenMenu(target) => return self.open_level_menu(target),
            NotifyIntent::SetLevel(target, level) => {
                return self.set_notify_level(target, level, states);
            }
            NotifyIntent::OpenSystemSettings => {
                return vec![Command::Notify(NotifyCommand::OpenSettings)];
            }
            NotifyIntent::Authorization(authorization) => {
                self.notifications.authorization = authorization;
                return Vec::new();
            }
            NotifyIntent::Clicked(key) => return self.notification_clicked(&key, states),
        }
        vec![self.save_notifications()]
    }

    fn save_notifications(&self) -> Command {
        Command::SaveNotifications(self.notifications.prefs.clone())
    }

    /// The menu of the displayed server, or of one of its places (F342).
    fn open_level_menu(&mut self, target: LevelTarget) -> Vec<Command> {
        self.notifications.menu = self.selected().map(|server| (server, target));
        Vec::new()
    }

    /// A level chosen in the menu, for the server it was opened on: kept,
    /// never sent to the server.
    fn set_notify_level(
        &mut self,
        target: LevelTarget,
        level: Level,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, _)) = self.notifications.menu.take() else {
            return Vec::new();
        };
        let (Some(slot), Some(state)) = (self.slot(server), states.state(server)) else {
            return Vec::new();
        };
        let address = slot.saved.address.to_string();
        let setting = match target {
            LevelTarget::Server => Setting::Server,
            LevelTarget::Place(place) => Setting::Place(place_kind(state, place), place),
        };
        self.notifications.prefs.set(&address, setting, level);
        vec![self.save_notifications()]
    }

    /// The levels of the channels that are gone are dropped (I1): the
    /// server gives the identifier of a deleted place to the next one.
    /// Compared to the whole layout, at each one received (welcome,
    /// change, refresh).
    pub(super) fn drop_gone_channel_levels(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        let address = self.slot(server)?.saved.address.to_string();
        let state = states.state(server)?;
        self.notifications
            .prefs
            .keep_channels(&address, |channel| {
                matches!(state.place(channel), Some(PlaceInfo::Channel(_)))
            })
            .then(|| self.save_notifications())
    }

    /// The level of a closed conversation is dropped (I1); only then, the
    /// list of conversations being read by pages.
    pub(super) fn drop_conversation_level(
        &mut self,
        server: ServerId,
        conversation: ChannelId,
    ) -> Option<Command> {
        let address = self.slot(server)?.saved.address.to_string();
        self.notifications
            .prefs
            .drop_conversation(&address, conversation)
            .then(|| self.save_notifications())
    }

    /// The levels of a removed server are forgotten (F342).
    pub(super) fn forget_levels(&mut self, address: &str) -> Option<Command> {
        self.notifications
            .prefs
            .forget(address)
            .then(|| self.save_notifications())
    }

    /// Opening the tab reads the authorization again (F348).
    pub(super) fn notifications_tab_opened(&self) -> Vec<Command> {
        vec![Command::Notify(NotifyCommand::Authorize)]
    }

    /// A click on a notification (F346): the window already came back;
    /// an open panel closes, so the place is in sight; the server opens
    /// on the place, or alone if the place is gone. A server no longer
    /// listed: nothing.
    fn notification_clicked(&mut self, key: &str, states: &dyn ServerStates) -> Vec<Command> {
        let Some(target) = Target::of_key(key) else {
            return Vec::new();
        };
        let server = self
            .slots
            .iter()
            .find(|slot| slot.saved.address.to_string() == target.address)
            .map(|slot| slot.id);
        match server {
            Some(server) => {
                self.close_panel();
                self.open_home_channel(server, target.place, states)
            }
            None => Vec::new(),
        }
    }

    /// A message received live (F341 to F344, F360): what
    /// [`notify::decide`] says becomes its sound, through `cue_allowed`,
    /// and its notification. Nothing for a place I do not see, nor for the
    /// note of a playback (F540).
    pub(super) fn message_received(
        &self,
        server: ServerId,
        message: &ChatMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if message.content.as_text().is_none() {
            return Vec::new();
        }
        let Some(incoming) = self.incoming(server, state, message, states) else {
            return Vec::new();
        };
        let decision = notify::decide(&incoming);
        let mut commands: Vec<Command> = decision
            .cue
            .and_then(|cue| self.cue_command(cue))
            .into_iter()
            .collect();
        if decision.notify
            && let Some(shown) = self
                .slot(server)
                .map(|slot| notification::of(self, slot, state, message))
        {
            commands.push(Command::Notify(NotifyCommand::Show(shown)));
        }
        commands
    }

    /// What `decide` needs to know of a message; `None` for a place I do
    /// not see.
    fn incoming(
        &self,
        server: ServerId,
        state: &ServerState,
        message: &ChatMessage,
        states: &dyn ServerStates,
    ) -> Option<Incoming> {
        let place = match state.place(message.channel_id)? {
            PlaceInfo::Channel(_) => MessagePlace::Channel,
            PlaceInfo::Conversation(_) => MessagePlace::Conversation,
        };
        let me = state.user_id();
        let author = if message.author_id == me {
            Author::Me
        } else if state.blocks(message.author_id) {
            Author::Blocked
        } else {
            Author::Other
        };
        // `@all` counts in a channel only, as the state admits it.
        let (named, everyone) = match &message.mentions {
            MentionSet::Users { users } => (users.contains(me), false),
            MentionSet::Everyone => (false, place == MessagePlace::Channel),
            MentionSet::Unknown => (false, false),
        };
        let prefs = &self.notifications.prefs;
        Some(Incoming {
            place,
            author,
            calls: Calls {
                me: named,
                everyone,
                reply: state.replies_to_me(message),
            },
            level: self.place_level(server, state, message.channel_id),
            sight: Sight {
                foreground: self.desktop.foreground,
                displayed: self.chat_shown(states) == Some((server, message.channel_id)),
            },
            status: self.presence.chosen,
            quiet: self.notifications.quiet.unwrap_or_default(),
            settings: Settings {
                system: prefs.system,
                everyone: prefs.everyone,
                replies: prefs.replies,
                quiet_sounds: prefs.quiet_sounds,
            },
        })
    }
}

/// Kind of a place of `state`, for the inheritance of its level; an
/// unknown one is taken for a channel.
pub(crate) fn place_kind(state: &ServerState, place: ChannelId) -> PlaceKind {
    match state.place(place) {
        Some(PlaceInfo::Conversation(_)) => PlaceKind::Conversation,
        Some(PlaceInfo::Channel(_)) | None => PlaceKind::Channel,
    }
}
