//! The theme of a server on screen (F506 to F511): what the rule of
//! [`shown`](super::super::themes::shown) is given, what each connected server
//! is asked, and the outcomes. Everything follows from
//! [`AppModel::settle_themes`], once after each thing that wakes the engine:
//! no action nor event has to think of it.

use disvoice_protocol::{ClientMessage, ServerMessage, ThemeEvent, ThemeId, ThemeRequest};

use super::super::backdrop::BackdropPicture;
use super::super::command::{Asked, Command};
use super::super::states::ServerStates;
use super::super::themes::PictureOf;
use super::super::themes::server::disk::{DiskChange, ImageLost};
use super::super::themes::server::session::{Fetched, Reply, Served, Step};
use super::super::themes::shown::{Scene, themed_server};
use super::transfers::TransferEvent;
use super::{AppModel, Slot};
use crate::address::ServerAddress;
use crate::servers::{Jitter, RequestError, ServerId};

impl AppModel {
    /// What decides of the applied theme (F508 to F511).
    pub(super) fn theme_scene(&self) -> Scene {
        let themes = self.interface.server_themes;
        let server = themed_server(self.screen, self.panel.as_ref(), themes);
        let slot = server.and_then(|server| self.slot(server));
        Scene {
            server: slot.map(|slot| slot.saved.address.clone()),
            choice: self.interface.theme,
            system: self.system_appearance,
        }
    }

    /// Image of the applied theme (F502).
    pub(crate) fn backdrop_picture(&self) -> Option<BackdropPicture> {
        self.themes.picture(&self.theme_scene())
    }

    /// The themes follow the servers and the screen: what a server announces
    /// is asked for, the image of the applied theme alone stays in memory.
    /// `spread` says how long the image of a theme that changes live waits.
    pub(crate) fn settle_themes(
        &mut self,
        states: &dyn ServerStates,
        spread: &dyn Jitter,
    ) -> Vec<Command> {
        let mut commands = self.settle_admin_themes(states);
        let shown = self.selected();
        let online = self.slots.iter().filter(|slot| slot.is_online());
        let served = online.filter_map(|slot| {
            Some(Served {
                server: slot.id,
                address: slot.saved.address.clone(),
                announced: states.state(slot.id)?.server_theme(),
                open: states.files_open(slot.id),
                shown: shown == Some(slot.id),
            })
        });
        let served: Vec<Served> = served.collect();
        let now = self.storage.clock.now();
        let steps = self.themes.sessions.settle(
            &mut self.themes.servers,
            &served,
            self.interface.server_themes,
            (now, spread),
        );
        commands.extend(steps.into_iter().map(order));
        let scene = self.theme_scene();
        commands.extend(self.themes.follow(&scene).map(|picture| match picture {
            PictureOf::Imported(id) => Command::ReadThemePicture(id),
            PictureOf::Server(address, theme) => Command::ReadServerThemePicture(address, theme),
        }));
        commands
    }

    /// Time until the image of a theme changed live is to be asked (F509).
    pub(crate) fn theme_image_due_in(&self) -> Option<std::time::Duration> {
        self.themes.sessions.due_in(self.storage.clock.now())
    }

    /// Answer to `fetch_server_theme`.
    pub(super) fn server_theme_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        let reply = match result {
            Ok(ServerMessage::Theme(ThemeEvent::ServerTheme { theme, .. })) => Reply::Theme(theme),
            Ok(_) => Reply::Failed,
            Err(error) => {
                tracing::info!("theme of a server not received: {error}");
                Reply::Failed
            }
        };
        let Some(address) = self.address_of(server) else {
            return Vec::new();
        };
        let (sessions, copies) = (&mut self.themes.sessions, &mut self.themes.servers);
        let step = sessions.answered(copies, (server, &address), (ticket, reply));
        step.map(order).into_iter().collect()
    }

    /// The fetch of the image of a server's theme; any other transfer is
    /// handed back.
    pub(crate) fn theme_transfer(
        &mut self,
        event: TransferEvent,
    ) -> Result<Vec<Command>, TransferEvent> {
        let TransferEvent::ThemeImage {
            server,
            theme,
            outcome,
        } = event
        else {
            return Err(event);
        };
        Ok(self.theme_image_fetched(server, theme, outcome))
    }

    fn theme_image_fetched(
        &mut self,
        server: ServerId,
        theme: ThemeId,
        outcome: Fetched,
    ) -> Vec<Command> {
        let Some(address) = self.address_of(server) else {
            return Vec::new();
        };
        let (sessions, copies) = (&mut self.themes.sessions, &mut self.themes.servers);
        let step = sessions.fetched(copies, (server, &address), (theme, outcome));
        step.map(order).into_iter().collect()
    }

    /// The image of the theme of a server, read again; its file no longer
    /// having it, it is asked again.
    pub(crate) fn server_theme_picture_read(
        &mut self,
        address: ServerAddress,
        theme: ThemeId,
        read: Result<BackdropPicture, ImageLost>,
    ) {
        match read {
            Ok(picture) => self.themes.servers.hold(address, theme, picture),
            Err(ImageLost) => self.themes.servers.image_lost(&address, theme),
        }
    }

    /// The server leaves the list: its copy goes with it (F509).
    pub(super) fn forget_server_theme(&mut self, slot: &Slot) -> Command {
        let address = slot.saved.address.clone();
        self.themes.servers.remove(&address);
        Command::ServerThemeDisk(DiskChange::Forget(address))
    }

    /// "Ignore server themes" (F510): applied everywhere at once.
    pub(super) fn toggle_server_themes(&mut self) -> Vec<Command> {
        self.interface.server_themes = self.interface.server_themes.toggled();
        vec![Command::SaveInterface(self.interface.clone())]
    }

    fn address_of(&self, server: ServerId) -> Option<ServerAddress> {
        self.slot(server).map(|slot| slot.saved.address.clone())
    }
}

/// A step, as a command.
fn order(step: Step) -> Command {
    match step {
        Step::Ask(server, ticket) => Command::Ask {
            server,
            message: ClientMessage::Theme(ThemeRequest::FetchServerTheme),
            asked: Asked::ServerTheme(ticket),
        },
        Step::Fetch(image) => Command::FetchThemeImage(image),
        Step::Cancel(server, theme) => Command::CancelThemeImage(server, theme),
        Step::Disk(change) => Command::ServerThemeDisk(change),
    }
}
