//! Two admins at work on one real server, each in their own application, with
//! what their administration page shows.

#![allow(dead_code)]

use std::sync::Arc;

use disvoice_client_core::Identity;
use disvoice_client_core::app::{
    AdminChannelIntent, AdminIntent, AdminPreviewsView, AdminTab, AdminView, AppHandle, AppView,
    DomainList, Field, Intent, LinkPreviewIntent, ModalView, PaneView, ScopeContentView,
    SelectView, SettingsPane, StorageIntent,
};
use disvoice_protocol::{ChannelAction, RightState, RoleId, SettingValue, SettingsScope};
use disvoice_server::{Config, RunningServer, ServerOptions};
use tempfile::TempDir;

use crate::common::open_server::start;
use crate::common::{app, listed_and_connected, shown_server, wait};
use crate::relay::Relay;

/// Role « Membre » of the server, then « Ami », which [`config`] creates.
pub const MEMBER: u64 = 4;
pub const FRIEND: u64 = 5;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

/// A text channel, and « Ami » besides the roles of every test server.
fn config(admins: &[String; 2]) -> Config {
    let visitor = "[[roles]]\nkind = \"visitor\"";
    let friend = format!(
        "[[roles]]\nname = \"Ami\"\ncolor = \"green\"\n\
         parent = \"Tout le monde\"\nrights = []\n\n{visitor}"
    );
    let defaults = OPEN_DEFAULTS.replace(visitor, &friend);
    let text = format!(
        "name = \"Chez nous\"\nmax_users = 10\nadmins = {admins:?}\n{defaults}[network]\n\
         bind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
    );
    Config::from_toml(&text).expect("valid test configuration")
}

/// A server and the folders of its two admins.
pub struct World {
    pub server: RunningServer,
    data: TempDir,
    admins: [TempDir; 2],
}

impl World {
    pub async fn start() -> Self {
        let admins = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let keys = admins.each_ref().map(|dir| {
            let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
            identity.public_key().to_hex()
        });
        let data = tempfile::tempdir().unwrap();
        let options = ServerOptions::new(config(&keys), data.path().to_path_buf());
        let server = start(options).await.expect("server start");
        Self {
            server,
            data,
            admins,
        }
    }

    pub fn port(&self) -> u16 {
        self.server.local_addr().port()
    }

    /// The first admin, behind a relay that changes the frames.
    pub async fn alice(
        &self,
        to_client: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
        to_server: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> (Admin, Relay) {
        let relay = Relay::start((self.data.path(), self.port()), to_client, to_server).await;
        let admin = Admin::join(&self.admins[0], relay.port, "alice").await;
        (admin, relay)
    }

    /// The second one, of the version of the server.
    pub async fn carol(&self) -> Admin {
        Admin::join(&self.admins[1], self.port(), "carol").await
    }
}

/// Adds the server of this port to this application.
pub fn adds_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// The application of an admin, its menu open.
pub struct Admin(AppHandle);

impl Admin {
    pub async fn join(dir: &TempDir, port: u16, nickname: &str) -> Self {
        let app = app(dir.path()).await;
        adds_server(&app, port, nickname);
        let admin = Self(app);
        let connected = |view: &AppView| {
            listed_and_connected(view, "Chez nous") && shown_server(view).is_some()
        };
        admin.sees("the server", connected).await;
        admin.acts(AdminIntent::Open);
        admin
    }

    pub fn acts(&self, intent: AdminIntent) {
        self.0.send(Intent::Admin(intent));
    }

    pub fn acts_on_previews(&self, intent: LinkPreviewIntent) {
        self.0.send(Intent::LinkPreview(intent));
    }

    pub fn saves_storage(&self) {
        self.0.send(Intent::Storage(StorageIntent::SaveLimits));
    }

    pub fn types(&self, field: Field, text: &str) {
        self.0.send(Intent::Edit(field, text.to_owned()));
    }

    pub async fn sees(&self, what: &str, done: impl Fn(&AppView) -> bool) -> Arc<AppView> {
        wait(&mut self.0.views(), what, done).await
    }

    /// Opens this tab and waits until `read` finds something in it.
    pub async fn opens<T>(&self, tab: AdminTab, read: impl Fn(&AppView) -> Option<T>) -> T {
        self.acts(AdminIntent::ShowTab(tab));
        let view = self.sees("the tab read", |view| read(view).is_some()).await;
        read(&view).unwrap()
    }

    /// Chooses this value in a dropdown of the limits of the videos.
    pub fn picks(&self, place: usize, value: &str) {
        let pick = self.shows(|view| {
            let mut selects = video_selects(view)?;
            let options = &selects.nth(place)?.options;
            let option = options.iter().find(|option| option.label == value)?;
            option.intent.clone().ok()
        });
        self.0.send(pick.expect("offered"));
    }

    /// What `read` finds on the screen now.
    pub fn shows<T>(&self, read: impl Fn(&AppView) -> Option<T>) -> Option<T> {
        read(&self.0.views().borrow())
    }

    /// Opens this part of the settings of the server.
    pub async fn opens_settings(&self, pane: SettingsPane) {
        self.opens(AdminTab::Channels, |view| menu(view).map(|_| ()))
            .await;
        let open = AdminChannelIntent::OpenSettings(SettingsScope::Server);
        self.acts(AdminIntent::Channels(open));
        self.acts(AdminIntent::Channels(AdminChannelIntent::ShowPane(pane)));
        self.sees("the settings read", |view| settings(view).is_some())
            .await;
    }
}

pub fn menu(view: &AppView) -> Option<&AdminView> {
    match view.modal.as_ref()? {
        ModalView::Admin(admin) => Some(admin),
        _ => None,
    }
}

pub fn previews(view: &AppView) -> Option<&AdminPreviewsView> {
    menu(view)?.link_previews.as_ref()
}

/// Domains allowed, then blocked.
pub fn domains(view: &AppView) -> Option<[Vec<String>; 2]> {
    let lists = &previews(view)?.settings.as_ref()?.lists;
    let named = |which| {
        let list = lists.iter().find(|list| list.list == which)?;
        Some(list.domains.iter().map(|row| row.name.clone()).collect())
    };
    Some([named(DomainList::Allowed)?, named(DomainList::Blocked)?])
}

pub fn previews_off(view: &AppView) -> Option<bool> {
    let settings = previews(view)?.settings.as_ref()?;
    Some(settings.state == "Aperçus de liens désactivés")
}

/// The limits of the videos: definition, frame rate and bitrate of a share,
/// definition and bitrate of a webcam, webcams in a channel.
fn video_selects(view: &AppView) -> Option<impl Iterator<Item = &SelectView>> {
    let groups = menu(view)?.server.video_limits.as_ref()?.groups.iter();
    Some(groups.flat_map(|group| group.selects.iter()))
}

/// Their values.
pub fn videos(view: &AppView) -> Option<Vec<String>> {
    Some(
        video_selects(view)?
            .map(|select| select.value.clone())
            .collect(),
    )
}

/// Maximum size of a file and quota of each member, as the fields say.
pub fn storage(view: &AppView) -> Option<[String; 2]> {
    let limits = menu(view)?.storage.as_ref()?.limits.as_ref()?;
    Some([&limits.max_file, &limits.member_quota].map(|field| field.text.clone()))
}

/// Do the figures, read again after a save, have this maximum size?
pub fn saved_file_size(view: &AppView, size: &str) -> bool {
    let tab = menu(view).and_then(|menu| menu.storage.as_ref());
    tab.is_some_and(|tab| {
        let figures = tab.figures.iter().flat_map(|figures| &figures.lines);
        !tab.reading && figures.into_iter().any(|line| line.value == size)
    })
}

pub fn settings(view: &AppView) -> Option<&ScopeContentView> {
    let settings = menu(view)?.channels.settings.as_ref()?;
    settings.content.as_ref().ok()
}

/// History and formatting of every channel.
pub fn history_and_formatting(view: &AppView) -> Option<[String; 2]> {
    match &settings(view)?.pane {
        PaneView::Others(others) => {
            let selects = [&others.history.select, &others.formatting.select];
            Some(selects.map(|select| select.value.clone()))
        }
        PaneView::Who(_) => None,
    }
}

/// Roles that may mention everyone, as the closed list says: « Membre, Ami ».
pub fn mention_everyone(view: &AppView) -> Option<String> {
    match &settings(view)?.pane {
        PaneView::Who(who) => {
            let mut lists = who.everywhere.iter().map(|allowed| &allowed.list);
            let list = lists.find(|list| list.title == "Mentionner tout le monde")?;
            Some(list.value.clone())
        }
        PaneView::Others(_) => None,
    }
}

pub fn set(value: SettingValue) -> AdminIntent {
    AdminIntent::Channels(AdminChannelIntent::Set(SettingsScope::Server, value))
}

/// Ticks this role for the mentions of everyone.
pub fn may_mention(role: u64) -> AdminIntent {
    AdminIntent::Channels(AdminChannelIntent::SetRole(
        SettingsScope::Server,
        ChannelAction::MentionEveryone,
        RoleId::new(role).unwrap(),
        RightState::Given,
    ))
}
