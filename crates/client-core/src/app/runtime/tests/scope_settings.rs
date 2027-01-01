//! Settings of the server, of a category and of a channel (F604, F611 to
//! F614), from the page of an admin against a real server: what a place follows,
//! what it has of its own, and what another admin changes meanwhile.

use disvoice_protocol::{ChannelAction, ChannelId, SettingsScope};
use disvoice_server::{Config, RunningServer, ServerOptions, start};

use super::admin::{admin_view, redeem};
use super::raw_admin::{RawAdmin, listing};
use super::{Client, OPEN_DEFAULTS, channel};
use crate::app::intent::AdminTarget;
use crate::app::intent::{AdminChannelIntent, AdminIntent, Intent, PlaceSpot, SettingsPane};
use crate::app::view::{
    AllowedView, AppView, CheckState, FollowedSelectView, OriginView, PaneView, ScopeContentView,
};

/// « accueil » outside any category, « salon » in « Jeux », all open to
/// everyone.
async fn with_a_category(data: &std::path::Path) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Chez nous\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[categories]]\nname = \"Jeux\"\n\
         [[categories.channels]]\nname = \"salon\"\ntype = \"voice\"\n"
    ));
    let config = config.expect("a valid configuration");
    let options = ServerOptions::new(config, data.to_path_buf());
    start(options).await.expect("server start")
}

fn act(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

/// The settings of this place, once read.
fn content(view: &AppView, scope: SettingsScope) -> Option<&ScopeContentView> {
    let settings = admin_view(view)?.channels.settings.as_ref();
    let settings = settings.filter(|settings| settings.scope == scope);
    settings?.content.as_ref().ok()
}

/// « Voir et rejoindre ».
fn seen_by(view: &AppView, scope: SettingsScope) -> Option<&AllowedView> {
    match &content(view, scope)?.pane {
        PaneView::Who(who) => who.everywhere.first(),
        PaneView::Others(_) => None,
    }
}

fn history(view: &AppView, scope: SettingsScope) -> Option<&FollowedSelectView> {
    match &content(view, scope)?.pane {
        PaneView::Others(others) => Some(&others.history),
        PaneView::Who(_) => None,
    }
}

fn messages(view: &AppView, scope: SettingsScope) -> Option<&FollowedSelectView> {
    match &content(view, scope)?.pane {
        PaneView::Others(others) => Some(&others.keep_messages),
        PaneView::Who(_) => None,
    }
}

type Setting = fn(&AppView, SettingsScope) -> Option<&FollowedSelectView>;

struct World {
    server: RunningServer,
    alice: Client,
    jeux: SettingsScope,
    accueil: ChannelId,
    salon: ChannelId,
}

impl World {
    async fn new(data: &std::path::Path) -> Self {
        let server = with_a_category(data).await;
        let token = server.admin_token().expect("first-start token");
        let mut alice = Client::launch().await;
        alice.add_server(&server, "alice").await;
        redeem(&mut alice, &token.to_hex()).await;
        alice.send(Intent::Admin(AdminIntent::Open));
        let view = alice
            .wait("the page", |view| admin_view(view).is_some())
            .await;
        let groups = &admin_view(&view).expect("the page").channels.groups;
        let category = groups.iter().find_map(|group| group.category.as_ref());
        let category_id = category.expect("Jeux").id;
        let id = |name| channel(&view, name).expect(name).id;
        Self {
            jeux: SettingsScope::Category { category_id },
            accueil: id("accueil"),
            salon: id("salon"),
            server,
            alice,
        }
    }

    fn salon(&self) -> SettingsScope {
        SettingsScope::Channel {
            channel_id: self.salon,
        }
    }

    fn accueil(&self) -> SettingsScope {
        SettingsScope::Channel {
            channel_id: self.accueil,
        }
    }

    async fn open(&mut self, scope: SettingsScope, pane: SettingsPane) -> AppView {
        self.alice
            .send(act(AdminChannelIntent::OpenSettings(scope)));
        self.alice.send(act(AdminChannelIntent::ShowPane(pane)));
        let read = |view: &AppView| content(view, scope).is_some();
        (*self.alice.wait("the settings read", read).await).clone()
    }

    /// Chooses this value of a setting of the place open.
    async fn choose(&mut self, scope: SettingsScope, setting: Setting, label: &str) {
        let view = self.alice.views.borrow().clone();
        let options = &setting(&view, scope).expect("shown").select.options;
        let option = options.iter().find(|option| option.label == label);
        let intent = option.expect(label).intent.clone();
        self.alice.send(intent.expect("a choice"));
    }

    /// Waits for this value, from there, or its own.
    async fn shows(&mut self, scope: SettingsScope, setting: Setting, value: &str, from: &str) {
        self.alice
            .wait(value, |view| {
                setting(view, scope).is_some_and(|found| {
                    let origin = match &found.origin {
                        OriginView::Above(name) => name.as_str(),
                        OriginView::Own(_) => "own",
                    };
                    found.select.value == value && origin == from
                })
            })
            .await;
    }

    /// Waits for who sees this place.
    async fn is_seen_by(&mut self, scope: SettingsScope, short: &str, except: Option<&str>) {
        self.alice
            .wait(short, |view| {
                seen_by(view, scope).is_some_and(|found| {
                    found.list.value == short && found.except.as_deref() == except
                })
            })
            .await;
    }

    /// Ticks or unticks this box of « Voir et rejoindre », unfolded first.
    async fn tick(&mut self, scope: SettingsScope, label: &str) {
        let view = self.alice.views.borrow().clone();
        let list = &seen_by(&view, scope).expect("shown").list;
        if list.rows.is_none() {
            self.alice.send(list.fold());
        }
        let rows = |view: &AppView| seen_by(view, scope).and_then(|seen| seen.list.rows.clone());
        let view = self
            .alice
            .wait("the boxes", |view| rows(view).is_some())
            .await;
        let rows = rows(&view).unwrap_or_default();
        let row = rows.iter().find(|row| row.label == label).expect(label);
        match &row.state {
            CheckState::Off(press) | CheckState::On(press) => self.alice.send(press.clone()),
            CheckState::Held(why) => panic!("greyed: {why}"),
        }
    }

    /// Waits for a question with this title, and says yes.
    async fn agrees(&mut self, title: &str) {
        let question = |view: &AppView| {
            let question = admin_view(view)?.question.clone();
            question.filter(|question| question.title == title)
        };
        let view = self
            .alice
            .wait(title, |view| question(view).is_some())
            .await;
        let asked = question(&view).expect("a question");
        self.alice.send(asked.confirm.expect("yes"));
    }

    fn gives_all_back(&self, scope: SettingsScope) {
        self.alice.send(act(AdminChannelIntent::ResetAll(scope)));
    }

    async fn shutdown(self) {
        self.alice.shutdown().await;
        self.server.shutdown().await;
    }
}

/// F611, F612, F613, F614: a value set for the server, then for the category,
/// then for the channel, each given back; a channel taken out of its category;
/// a shorter duration asked about for all the channels that follow.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_setting_goes_down_the_three_levels() {
    let data = tempfile::tempdir().expect("temporary folder");
    let mut world = World::new(data.path()).await;
    let (server, jeux, salon) = (SettingsScope::Server, world.jeux, world.salon());
    world.open(server, SettingsPane::Others).await;
    world.choose(server, history, "Complet").await;
    world.shows(server, history, "Complet", "own").await;
    world.open(salon, SettingsPane::Others).await;
    world.shows(salon, history, "Complet", "serveur").await;

    world.open(jeux, SettingsPane::Others).await;
    world.choose(jeux, history, "Depuis l'arrivée").await;
    world.shows(jeux, history, "Depuis l'arrivée", "own").await;
    world.open(salon, SettingsPane::Others).await;
    world
        .shows(salon, history, "Depuis l'arrivée", "Jeux")
        .await;

    world.choose(salon, history, "Complet").await;
    world.shows(salon, history, "Complet", "own").await;
    world
        .choose(salon, history, "Comme la catégorie (Depuis l'arrivée)")
        .await;
    world
        .shows(salon, history, "Depuis l'arrivée", "Jeux")
        .await;

    // Out of the category, with the settings open: back to the server.
    let moved = AdminTarget::Channel(world.salon);
    let out = AdminChannelIntent::Drop(moved, PlaceSpot::First);
    world.alice.send(act(out));
    world.shows(salon, history, "Complet", "serveur").await;

    // Both channels follow the server: one window for the two.
    world.open(server, SettingsPane::Others).await;
    world.choose(server, messages, "7 jours").await;
    world.agrees("2 canaux seront gardés moins longtemps").await;
    world.shows(server, messages, "7 jours", "own").await;
    world.shutdown().await;
}

/// F604, F609, F611, F612: the roles of a category; another admin gives a
/// channel an empty list of its own while the panel is open, which the category
/// then names; given back, the server asks first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_sees_a_category_and_what_another_admin_changes() {
    let data = tempfile::tempdir().expect("temporary folder");
    let mut world = World::new(data.path()).await;
    let mut dora = RawAdmin::named_by(&mut world.alice, &world.server).await;
    world.alice.send(Intent::Admin(AdminIntent::ShowTab(
        crate::app::intent::AdminTab::Channels,
    )));
    let (jeux, salon) = (world.jeux, world.salon());
    world.open(jeux, SettingsPane::Who).await;
    world.tick(jeux, "Tout le monde").await;
    world.is_seen_by(jeux, "Admin seulement", None).await;
    world.tick(jeux, "Tout le monde").await;
    world
        .agrees("« salon » sera visible par plus de monde")
        .await;
    world.is_seen_by(jeux, "Tout le monde", None).await;

    dora.asks(listing(world.salon, ChannelAction::View, false))
        .await;
    let except = Some("Sauf salon");
    world.is_seen_by(jeux, "Tout le monde", except).await;
    let view = world.open(salon, SettingsPane::Who).await;
    let channels = &admin_view(&view).expect("the page").channels;
    let mut rows = channels.groups.iter().flat_map(|group| &group.channels);
    let row = rows.find(|row| row.id == world.salon).expect("its row");
    assert!(row.gear.as_ref().is_some_and(|gear| gear.own), "a dot");
    world.is_seen_by(salon, "Admin seulement", None).await;
    world.gives_all_back(salon);
    world
        .agrees("« salon » sera visible par plus de monde")
        .await;
    world.is_seen_by(salon, "Tout le monde", None).await;
    let accueil = world.accueil();
    world.open(accueil, SettingsPane::Who).await;
    world.is_seen_by(accueil, "Tout le monde", None).await;
    world.shutdown().await;
}
