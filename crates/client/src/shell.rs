//! Root of the main window: the backdrop ([`Backdrop`], F157) under everything
//! else, then the application ([`Root`]) and, on top, the images of
//! the watched videos and of the launcher ([`ShareViewer`], F185, F461), painted
//! at the places the call view leaves them ([`VideoPlaces`]), and the layer that holds the
//! YouTube player ([`PlayerLayer`]), which draws nothing. The zones of the title
//! bar are written again in each frame ([`TitleZones`], F556). These are sibling entities; the backdrop
//! and `Root` are drawn cached (`AnyView::cached`): a share image
//! only redraws its surface and its layer, never the backdrop, the
//! call view, the chat or the channels.

use std::path::PathBuf;

use disvoice_client_core::app::{AppHandle, DesktopIntent, Intent};
use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, Subscription, Window, div,
};

use crate::backdrop::Backdrop;
use crate::intents::Intents;
use crate::root::Root;
use crate::theme;
use crate::views::player_layer::PlayerLayer;
use crate::views::player_windows::{PlayerSystems, PlayerWindows};
use crate::views::video::Videos;
use crate::views::viewer::ShareViewer;
use crate::views::{Places, TitleZones};

/// Content of the main window.
pub(crate) struct Shell {
    backdrop: Entity<Backdrop>,
    root: Entity<Root>,
    viewer: Entity<ShareViewer>,
    player: Entity<PlayerLayer>,
    /// Zones of the title bar, recorded by the root (F556).
    title_zones: TitleZones,
    /// The window in the foreground or not, for the engine (F324).
    _activation: Subscription,
}

impl Shell {
    pub(crate) fn new(
        mut engine: AppHandle,
        log_file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let views = engine.views();
        let screens = engine.views();
        let sender = engine.sender();
        let videos = Videos {
            feeds: engine.videos(),
            preview: engine.launcher_preview(),
            own: engine.own_videos(),
            intents: Intents::new(engine.sender()),
        };
        let places = Places::default();
        let (shown, laid) = (places.videos.clone(), places.player.clone());
        let title_zones = places.title.clone();
        let commands = engine.take_player_commands();
        let intents = Intents::new(engine.sender());
        let systems = PlayerSystems::default();
        let (opened, engine_views) = (systems.clone(), engine.views());
        let player = cx.new(|cx| {
            let windows = PlayerWindows::new(opened, intents, cx.weak_entity());
            PlayerLayer::new((commands, engine_views), laid, windows, window, cx)
        });
        let viewer = cx.new(|cx| ShareViewer::new(views, videos, shown, systems, window, cx));
        let system_themes = engine.system_themes().clone();
        let backdrop = cx.new(|cx| Backdrop::new(screens, &system_themes, window, cx));
        let drawn = backdrop.clone();
        let root = cx.new(|cx| Root::new(engine, log_file, places, drawn, window, cx));
        let activation = cx.observe_window_activation(window, move |_, window, _| {
            let active = window.is_window_active();
            let _ = sender.send(Intent::Desktop(DesktopIntent::Foreground(active)));
        });
        Self {
            backdrop,
            root,
            viewer,
            player,
            title_zones,
            _activation: activation,
        }
    }

    #[cfg(feature = "measure")]
    /// The application view, for the measures (T83).
    pub(crate) fn root(&self) -> &Entity<Root> {
        &self.root
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let backdrop = AnyView::from(self.backdrop.clone())
            .cached(StyleRefinement::default().absolute().inset_0().size_full());
        let app = AnyView::from(self.root.clone())
            .cached(StyleRefinement::default().flex_1().h_full().min_w_0());
        // The images and the player come after the root: they read the places
        // the call view just recorded.
        div()
            .relative()
            .size_full()
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(backdrop)
            .child(div().absolute().inset_0().flex().child(app))
            // After the root, whose drawing records them: GPUI forgets them
            // when it takes back the cached one.
            .child(self.title_zones.renew())
            .child(self.viewer.clone())
            .child(self.player.clone())
    }
}
