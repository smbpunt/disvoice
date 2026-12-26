//! The model and the server states of a test, driven as the engine does.

use disvoice_protocol::{Role, ServerMessage};

use super::super::AppModel;
use super::{TestStates, saved, slide, themes, welcome};
use crate::app::command::{Command, Origin};
use crate::app::intent::{Intent, SelectIntent, Slider};
use crate::app::model::bodies::drawn::Messages;
use crate::app::model::bodies::wakes::{after_event, after_intent};
use crate::app::time::TimeZoneChoice;
use crate::app::view::{AppView, MainView, SelectView, ServerView};
use crate::server_list::ServerList;
use crate::servers::{ConnectionStatus, Jitter, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Model and server states, kept as the engine keeps them.
pub(crate) struct Harness {
    pub(super) model: AppModel,
    pub(super) states: TestStates,
    /// Draw of the wait before the image of a theme changed live (F509).
    pub(super) spread: Drawn,
}

/// Randomness that always draws this number.
pub(super) struct Drawn(pub(super) f64);

impl Jitter for Drawn {
    fn sample(&self) -> f64 {
        self.0
    }
}

impl Harness {
    /// The window in the foreground, as the interface says at opening.
    pub(super) fn new() -> Self {
        let mut model = AppModel::new(ServerList::default(), TimeZoneChoice::Fixed(0), themes());
        model.desktop.foreground = true;
        Self {
            model,
            states: TestStates::default(),
            spread: Drawn(0.5),
        }
    }

    /// The themes follow, as after each thing that wakes the engine.
    pub(super) fn settle_themes(&mut self) -> Vec<Command> {
        self.model.settle_themes(&self.states, &self.spread)
    }

    pub(super) fn intent(&mut self, intent: Intent) -> Vec<Command> {
        self.wake(after_intent(&intent), |harness| {
            let mut commands = harness.model.handle_intent(intent, &harness.states);
            commands.extend(harness.settle_themes());
            harness.apply_local(&commands);
            commands
        })
    }

    /// One wake-up of the engine, then what precedes each published screen.
    /// One said to keep the displayed messages is checked: a screen is
    /// published before and after, and the second compares them with those
    /// drawn again (`view::chat`).
    fn wake(
        &mut self,
        messages: Messages,
        act: impl FnOnce(&mut Self) -> Vec<Command>,
    ) -> Vec<Command> {
        let checked = messages == Messages::Kept;
        if checked {
            self.model.next_view(&self.states);
        }
        let commands = act(self);
        self.model.woken(messages, &commands);
        self.model.settle_unheard(&self.states);
        if checked {
            self.model.next_view(&self.states);
            // The test may then change the states by itself.
            self.model.woken(Messages::Redrawn, &[]);
        }
        self.model.sync_bodies(&self.states);
        commands
    }

    /// Click on a slider's bar (R6): press at `permille` thousandths,
    /// then release; the commands of both.
    pub(super) fn click(&mut self, slider: Slider, permille: i32) -> Vec<Command> {
        let mut commands = self.intent(slide(slider, permille));
        commands.extend(self.intent(Intent::ReleaseSlider(slider)));
        commands
    }

    /// Server event, applied first to its state.
    pub(super) fn event(&mut self, server: ServerId, kind: ServerEventKind) -> Vec<Command> {
        self.wake(after_event(&kind), |harness| {
            harness.apply_event(server, kind)
        })
    }

    fn apply_event(&mut self, server: ServerId, kind: ServerEventKind) -> Vec<Command> {
        if let ServerEventKind::Message(message) = &kind
            && let Some(state) = self.states.servers.get_mut(&server)
        {
            state.apply(message);
        }
        // The file session opens with the connection, as in the manager.
        if let ServerEventKind::Status(status) = &kind {
            if *status == ConnectionStatus::Connected {
                self.states.open.insert(server);
            } else {
                self.states.open.remove(&server);
            }
        }
        let mut commands = self
            .model
            .handle_event(&ServerEvent { server, kind }, &self.states);
        commands.extend(self.settle_themes());
        self.apply_local(&commands);
        commands
    }

    pub(super) fn message(&mut self, server: ServerId, message: ServerMessage) -> Vec<Command> {
        self.event(server, ServerEventKind::Message(Box::new(message)))
    }

    /// Server of the list, connected and synchronized; returns the effects of
    /// the synchronization. The client opens on the home (F150): the first
    /// connected server is then displayed as by a click in "Your
    /// servers", and the effects of that click are returned too.
    pub(super) fn connect(&mut self, id: u32, name: &str, role: Role) -> Vec<Command> {
        let first = self.model.slots.is_empty();
        let mut commands = self.connect_in_background(id, name, role);
        if first {
            commands.extend(self.intent(Intent::SelectServer(ServerId(id))));
        }
        commands
    }

    /// Server of the list, connected and synchronized, without changing
    /// what is displayed.
    pub(super) fn connect_in_background(
        &mut self,
        id: u32,
        name: &str,
        role: Role,
    ) -> Vec<Command> {
        let server = ServerId(id);
        let address = format!("serveur{id}.example.org");
        self.model.saved.add(saved(&address));
        self.model
            .server_added(saved(&address), Origin::Saved, Ok(server));
        // As the link says it: `welcome`, then connected.
        self.states
            .servers
            .insert(server, ServerState::from_welcome(&welcome(name, role)));
        let mut commands = self.event(server, ServerEventKind::Synchronized);
        commands.extend(self.event(server, ServerEventKind::Status(ConnectionStatus::Connected)));
        commands
    }

    /// Opens a dropdown and clicks on this value.
    pub(super) fn choose(&mut self, view: &SelectView, label: &str) -> Vec<Command> {
        self.intent(view.opening().expect("something to choose"));
        let place = view.options.iter().position(|option| option.label == label);
        let place = place.unwrap_or_else(|| panic!("{label} not offered: {view:?}"));
        self.intent(Intent::Select(SelectIntent::Choose(place)))
    }

    pub(super) fn view(&self) -> AppView {
        self.model.view(&self.states)
    }

    /// Main part of a synchronized server.
    pub(super) fn server_view(&self) -> ServerView {
        match self.view().main {
            MainView::Server(server) => *server,
            other => panic!("server expected, got {other:?}"),
        }
    }

    /// Local effects of the engine, as [`TestStates::apply_local`].
    pub(super) fn apply_local(&mut self, commands: &[Command]) {
        self.states.apply_local(commands);
    }
}
