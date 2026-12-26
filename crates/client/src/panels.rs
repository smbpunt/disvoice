//! The window cut into panels, each its own entity, drawn cached
//! (`AnyView::cached`): a wheel over the thread, a caret that blinks, a GIF or
//! the pointer over the channels draw their panel, and GPUI replays the last
//! draw of the others. GPUI draws everything again under a cached view that
//! changed: what holds the panels, the root and the shell, is never cached.
//!
//! - A panel is drawn again when its part of the screen changed ([`parts`]),
//!   when GPUI tells it so (hover, scroll, one of its fields), or with the
//!   whole window: other language, focus or bounds ([`Panels::redraw`]), other
//!   theme (`theme::apply`).
//! - What a draw leaves behind belongs to the panel that drew it: pictures
//!   asked for, scrolls, places of the videos. Its next draw clears that,
//!   never that of another panel.
//! - Under the settings page, opaque, the others are not drawn at all; what
//!   their last draw showed stays, for the draw that brings them back.
//!   Otherwise a panel off the screen forgets everything.

mod fitted;
pub(crate) mod parts;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::AppView;
use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Context, Entity, IntoElement, Pixels, Render,
    Window, size,
};

pub(crate) use self::fitted::{Edge, fitted};
use self::parts::{CallBar, Center, Channels, Cover, Notices, Side, TopBar};
use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::attachments::{self, NearPictures, PictureCache, Pictures};
use crate::views::launcher::Thumbnails;
use crate::views::scrolls::Scrolls;
use crate::views::select::OpenList;
use crate::views::{Ctx, VideoPlaces};
use crate::{screen, views};

/// The panels of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelKind {
    TopBar,
    Notices,
    Channels,
    Center,
    Side,
    CallBar,
    /// What goes over the others: settings page, dialogs, image viewer,
    /// launcher.
    Cover,
}

impl PanelKind {
    pub(crate) const ALL: [Self; 7] = [
        Self::TopBar,
        Self::Notices,
        Self::Channels,
        Self::Center,
        Self::Side,
        Self::CallBar,
        Self::Cover,
    ];

    /// Does the panel draw something else on `new` than on `old`?
    fn changed(self, old: &AppView, new: &AppView) -> bool {
        match self {
            Self::TopBar => TopBar::of(old) != TopBar::of(new),
            Self::Notices => Notices::of(old) != Notices::of(new),
            Self::Channels => Channels::of(old) != Channels::of(new),
            Self::Center => Center::of(old) != Center::of(new),
            Self::Side => Side::of(old) != Side::of(new),
            Self::CallBar => CallBar::of(old) != CallBar::of(new),
            Self::Cover => Cover::of(old) != Cover::of(new),
        }
    }

    /// Does the panel have something to draw on `view`?
    fn has_part(self, view: &AppView) -> bool {
        match self {
            Self::TopBar | Self::Center => true,
            Self::Notices => Notices::of(view).is_some(),
            Self::Channels => Channels::of(view).is_some(),
            Self::Side => Side::of(view).is_some(),
            Self::CallBar => CallBar::of(view).is_some(),
            Self::Cover => Cover::of(view).is_some(),
        }
    }

    /// Where the panel is on `view`.
    pub(crate) fn presence(self, view: &AppView) -> Presence {
        if !self.has_part(view) {
            Presence::Gone
        } else if self != Self::Cover && view.settings_page() {
            Presence::Covered
        } else {
            Presence::Drawn
        }
    }
}

/// Where a panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Drawn,
    /// Under the settings page, not drawn, and soon back.
    Covered,
    Gone,
}

/// What the panels draw with, besides the screen.
pub(crate) struct Shared {
    pub(crate) intents: Intents,
    pub(crate) inputs: Vec<Entity<TextInput>>,
    /// Message thread of the displayed chat.
    pub(crate) chat_list: ChatList,
    /// Client log file.
    pub(crate) log_file: PathBuf,
    /// Open list of the dropdowns, which takes the keyboard (F484).
    pub(crate) open_list: OpenList,
    /// Thumbnails of the launcher (F452).
    pub(crate) thumbnails: Thumbnails,
    /// Backdrop of the window, for the preview of the theme (F494).
    pub(crate) backdrop: Entity<Backdrop>,
}

/// Places of the videos (F185, F461), read by the layer above.
#[derive(Clone, Default)]
pub(crate) struct Places {
    /// Those of the call view.
    pub(crate) call: VideoPlaces,
    /// That of the preview of the launcher (F480).
    pub(crate) launcher: VideoPlaces,
}

/// A panel, and what its last draw left behind.
pub(crate) struct Panel {
    kind: PanelKind,
    view: Arc<AppView>,
    shared: Rc<Shared>,
    presence: Presence,
    /// Thumbnails, avatars, the GIF under the pointer, the image of the
    /// viewer (F240 to F242).
    pub(crate) pictures: Entity<PictureCache>,
    pub(crate) near: NearPictures,
    pub(crate) scrolls: Scrolls,
    pub(crate) video_places: VideoPlaces,
    /// Width and height of the content, for a panel as high as it.
    pub(crate) height: Option<(Pixels, Pixels)>,
    /// Draws so far, that is without those GPUI replayed.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) draws: usize,
}

impl Panel {
    fn follow(&mut self, view: &Arc<AppView>, cx: &mut Context<Self>) {
        let changed = self.kind.changed(&self.view, view);
        self.view = Arc::clone(view);
        if changed {
            self.redraw(cx);
        }
    }

    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.height = None;
        cx.notify();
    }

    /// The window is about to be drawn, this panel being there or not.
    fn set_presence(&mut self, presence: Presence, window: &mut Window, cx: &mut Context<Self>) {
        if presence == self.presence {
            return;
        }
        self.presence = presence;
        match presence {
            Presence::Drawn => {}
            Presence::Covered => self.video_places.clear(),
            Presence::Gone => {
                self.video_places.clear();
                self.scrolls.leave();
                PictureCache::leave(&self.pictures, window, cx);
                self.near.after_draw(window, &self.shared.intents);
                if self.kind == PanelKind::Cover {
                    self.shared.thumbnails.follow(None, window);
                }
            }
        }
    }

    /// Clears what the previous draw left: this one leaves its own.
    fn begin_draw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind {
            PanelKind::Center => self.shared.chat_list.recheck_after_frame(window),
            PanelKind::Cover => {
                let launcher = self.view.launcher.as_ref();
                self.shared.thumbnails.follow(launcher, window);
            }
            PanelKind::TopBar
            | PanelKind::Notices
            | PanelKind::Channels
            | PanelKind::Side
            | PanelKind::CallBar => {}
        }
        // The pictures the previous draw did not ask for leave (T75).
        PictureCache::sweep(&self.pictures, window, cx);
        self.near.after_draw(window, &self.shared.intents);
        self.scrolls.begin_draw();
        // The call view will record the place of the videos it draws.
        self.video_places.clear();
    }

    pub(crate) fn content(&self, window: &Window, cx: &App) -> AnyElement {
        let theme = theme::current(cx);
        let view = &*self.view;
        let shared = &*self.shared;
        let ctx = Ctx {
            theme: &theme,
            lang: view.lang,
            intents: &shared.intents,
            inputs: &shared.inputs,
            chat_list: &shared.chat_list,
            log_file: &shared.log_file,
            video_places: &self.video_places,
            open_list: &shared.open_list,
            pictures: &self.pictures,
            near: &self.near,
            scrolls: &self.scrolls,
            thumbnails: &shared.thumbnails,
            backdrop: &shared.backdrop,
        };
        let content = match self.kind {
            PanelKind::TopBar => {
                let bar = TopBar::of(view);
                return views::top_bar::render(&bar, &ctx, window, cx).into_any_element();
            }
            PanelKind::Center => Some(views::main_area::center(&Center::of(view), &ctx, cx)),
            PanelKind::Notices => {
                Notices::of(view).map(|part| views::main_area::notices(&part, &ctx))
            }
            PanelKind::Channels => {
                Channels::of(view).map(|part| views::channels::render(&part, &ctx))
            }
            PanelKind::Side => Side::of(view).map(|part| views::side_panel::render(&part, &ctx)),
            PanelKind::CallBar => {
                CallBar::of(view).map(|part| views::call_bar::render(&part, &ctx))
            }
            PanelKind::Cover => Cover::of(view).map(|part| screen::cover(&part, &ctx, window, cx)),
        };
        content.map_or_else(
            || gpui::Empty.into_any_element(),
            IntoElement::into_any_element,
        )
    }

    /// Height of the content at this width, measured once for each change of
    /// it. Only for what draws no picture and records no place: this is not a
    /// draw of the panel.
    fn height_for(&mut self, width: Pixels, window: &mut Window, cx: &mut App) -> Pixels {
        if let Some((measured, height)) = self.height
            && measured == width
        {
            return height;
        }
        let room = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
        let mut content = self.content(window, cx);
        let height = content.layout_as_root(room, window, cx).height;
        self.height = Some((width, height));
        height
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(all(test, target_os = "macos"))]
        {
            self.draws += 1;
        }
        self.begin_draw(window, cx);
        self.content(window, cx)
    }
}

/// All the panels of a window.
pub(crate) struct Panels {
    all: [Entity<Panel>; PanelKind::ALL.len()],
    pictures: Pictures,
}

impl Panels {
    /// The panels on their first screen, which leave the places of the videos
    /// in `places`.
    pub(crate) fn new(
        view: &Arc<AppView>,
        shared: &Rc<Shared>,
        places: &Places,
        cx: &mut App,
    ) -> Self {
        let pictures = Pictures::new(cx);
        pictures.set_sources(attachments::sources(view), cx);
        let mut near: Option<NearPictures> = None;
        let all = PanelKind::ALL.map(|kind| {
            cx.new(|cx| {
                let id = cx.entity_id();
                let near = match &near {
                    Some(first) => first.beside(id),
                    None => near.insert(NearPictures::new(id)).clone(),
                };
                Panel {
                    kind,
                    view: Arc::clone(view),
                    shared: Rc::clone(shared),
                    presence: Presence::Gone,
                    pictures: pictures.cache(id, cx),
                    near,
                    scrolls: Scrolls::default(),
                    video_places: match kind {
                        PanelKind::Center => places.call.clone(),
                        PanelKind::Cover => places.launcher.clone(),
                        PanelKind::TopBar
                        | PanelKind::Notices
                        | PanelKind::Channels
                        | PanelKind::Side
                        | PanelKind::CallBar => VideoPlaces::default(),
                    },
                    height: None,
                    #[cfg(all(test, target_os = "macos"))]
                    draws: 0,
                }
            })
        });
        Self { all, pictures }
    }

    pub(crate) fn get(&self, kind: PanelKind) -> &Entity<Panel> {
        // In the order of the variants.
        &self.all[kind as usize]
    }

    /// New screen: the panels whose part changed are drawn again.
    pub(crate) fn follow(&self, view: &Arc<AppView>, cx: &mut App) {
        self.pictures.set_sources(attachments::sources(view), cx);
        for panel in &self.all {
            panel.update(cx, |panel, cx| panel.follow(view, cx));
        }
    }

    /// Everything is drawn again: something that is in no part changed.
    pub(crate) fn redraw(&self, cx: &mut App) {
        for panel in &self.all {
            panel.update(cx, Panel::redraw);
        }
    }

    /// The window is about to be drawn on `view`.
    pub(crate) fn begin_draw(&self, view: &AppView, window: &mut Window, cx: &mut App) {
        for (kind, panel) in PanelKind::ALL.into_iter().zip(&self.all) {
            let presence = kind.presence(view);
            panel.update(cx, |panel, cx| panel.set_presence(presence, window, cx));
        }
    }
}

/// What the picture measures drive and read (T83): the thread and its panel.
#[cfg(feature = "measure")]
pub(crate) struct Measured {
    /// View of the panel, notified as a scroll of the thread does.
    pub(crate) panel: gpui::EntityId,
    pub(crate) thread: gpui::ListState,
    pub(crate) pictures: Entity<PictureCache>,
    pub(crate) near: NearPictures,
}

#[cfg(feature = "measure")]
impl Panels {
    pub(crate) fn measured(&self, cx: &App) -> Measured {
        let center = self.get(PanelKind::Center);
        let panel = center.read(cx);
        Measured {
            panel: center.entity_id(),
            thread: panel.shared.chat_list.state().clone(),
            pictures: panel.pictures.clone(),
            near: panel.near.clone(),
        }
    }
}
