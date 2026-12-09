//! Image du partage regardé dans la vue d'appel (F185), et fenêtres du
//! partage (F154).
//!
//! L'image n'est pas dans l'arbre de la racine : une entité qu'on notifie
//! fait redessiner toutes les vues qui la contiennent, et la racine (chat,
//! salons, vue d'appel) se redessinerait à chaque image. [`ShareViewer`]
//! est donc une entité sœur de la racine, posée par-dessus elle. La vue
//! d'appel ne dessine qu'une place vide ([`VideoSlot::marker`]), dont elle
//! relève le rectangle quand elle se place à l'écran ; [`ShareViewer`]
//! peint l'image ([`VideoSurface`], dans son entité à elle) dans ce
//! rectangle, au même tour de dessin. Une nouvelle image ne redessine que
//! la surface, ce calque et la coquille ; la racine et le fond, en cache,
//! sont repris tels quels.
//!
//! [`ShareViewer`] ouvre et ferme aussi, d'après le modèle, la fenêtre à
//! part ([`super::share_window`]) et la fenêtre plein écran
//! ([`super::viewer_window`]). Une seule chaîne de décodage (celle du
//! moteur) et une seule image affichée à la fois : chaque changement
//! retire d'abord l'image de là où elle n'est plus, puis la montre là où
//! elle va.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{AppView, Intent, ShareIntent, VideoFeed, ViewerView};
use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Render, Style,
    Styled as _, Task, Window, WindowHandle, canvas, div,
};
use tokio::sync::watch;

use super::share_window::{self, ShareWindow, show_video};
use super::video::VideoSurface;
use super::viewer_window::{self, FullscreenViewer};
use crate::intents::Intents;

/// Place de l'image dans la vue d'appel, en coordonnées de la fenêtre :
/// relevée par la vue d'appel, lue par [`ShareViewer`].
#[derive(Clone, Default)]
pub(crate) struct VideoSlot(Rc<Cell<Option<Bounds<Pixels>>>>);

impl VideoSlot {
    /// Oublie la place : la racine se redessine, peut-être sans elle.
    pub(crate) fn clear(&self) {
        self.0.set(None);
    }

    /// Place vide, de toute la taille de son parent, qui relève son
    /// rectangle quand elle se place à l'écran.
    pub(crate) fn marker(&self) -> impl IntoElement {
        let slot = self.clone();
        canvas(
            move |bounds, _, _| slot.0.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .size_full()
    }
}

/// Partage regardé : son image dans la vue d'appel, ses fenêtres.
pub(crate) struct ShareViewer {
    intents: Intents,
    feed: VideoFeed,
    viewer: Option<ViewerView>,
    /// L'image est à l'écran au centre de la vue d'appel (modèle).
    in_call: bool,
    /// Image dans la vue d'appel ; absente ailleurs.
    surface: Option<Entity<VideoSurface>>,
    slot: VideoSlot,
    window: Option<WindowHandle<ShareWindow>>,
    fullscreen: Option<WindowHandle<FullscreenViewer>>,
    _views: Task<()>,
}

impl ShareViewer {
    /// Suit les écrans du moteur pour n'en garder que le partage regardé.
    pub(crate) fn new(
        mut views: watch::Receiver<Arc<AppView>>,
        feed: VideoFeed,
        intents: Intents,
        slot: VideoSlot,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let (viewer, in_call) = {
                    let view = views.borrow_and_update();
                    (view.share.viewer.clone(), view.share_in_call())
                };
                let updated =
                    this.update_in(cx, |this, window, cx| this.set(viewer, in_call, window, cx));
                if updated.is_err() || views.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            intents,
            feed,
            viewer: None,
            in_call: false,
            surface: None,
            slot,
            window: None,
            fullscreen: None,
            _views: task,
        }
    }

    /// Nouvel état du partage regardé ; rien à faire s'il n'a pas changé.
    /// Retire l'image de là où elle n'est plus avant de la montrer ailleurs.
    fn set(
        &mut self,
        viewer: Option<ViewerView>,
        in_call: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if viewer == self.viewer && in_call == self.in_call {
            return;
        }
        let fullscreen = viewer.as_ref().filter(|viewer| viewer.place.fullscreen());
        if fullscreen.is_none()
            && let Some(handle) = self.fullscreen.take()
        {
            viewer_window::close(handle, cx);
        }
        if !in_call {
            show_video(&mut self.surface, None, &self.feed, window, cx);
        }
        self.follow_window(viewer.as_ref(), cx);
        if in_call {
            let lang = viewer.as_ref().map(|viewer| viewer.lang);
            show_video(&mut self.surface, lang, &self.feed, window, cx);
        }
        match (fullscreen, self.fullscreen) {
            (Some(viewer), Some(handle)) => {
                viewer_window::follow_lang(handle, &viewer.title, viewer.lang, cx);
            }
            (Some(viewer), None) => self.open_fullscreen(viewer, cx),
            (None, _) => {}
        }
        self.viewer = viewer;
        self.in_call = in_call;
        cx.notify();
    }

    /// Ouvre, met à jour ou ferme la fenêtre à part (F154).
    fn follow_window(&mut self, viewer: Option<&ViewerView>, cx: &mut Context<Self>) {
        let wanted = viewer.filter(|viewer| viewer.place.window_open());
        match (wanted, self.window.take()) {
            (Some(viewer), Some(handle)) => {
                let updated = handle.update(cx, |share, window, cx| {
                    share.set(viewer.clone(), window, cx);
                });
                // Fenêtre disparue sans passer par le modèle : il ramène le
                // partage dans la vue d'appel, comme pour une fermeture par
                // le système.
                match updated {
                    Ok(()) => self.window = Some(handle),
                    Err(_) => self.intents.send(Intent::Share(ShareIntent::BringBack)),
                }
            }
            (Some(viewer), None) => {
                self.window = share_window::open(viewer, self.feed.clone(), &self.intents, cx);
                // Fenêtre refusée : le modèle ramène le partage dans la vue
                // d'appel.
                if self.window.is_none() {
                    self.intents.send(Intent::Share(ShareIntent::BringBack));
                }
            }
            (None, Some(handle)) => share_window::close(handle, cx),
            (None, None) => {}
        }
    }

    /// Ouvre la fenêtre plein écran, sur l'écran de la fenêtre à part si
    /// elle est ouverte, sinon sur l'écran principal.
    fn open_fullscreen(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        let display = self.window.and_then(|handle| {
            handle
                .update(cx, |_, window, cx| {
                    window.display(cx).map(|display| display.id())
                })
                .ok()
                .flatten()
        });
        let feed = self.feed.clone();
        self.fullscreen =
            viewer_window::open(&viewer.title, viewer.lang, feed, &self.intents, display, cx);
        // Fenêtre refusée : le modèle revient d'où il venait.
        if self.fullscreen.is_none() {
            self.intents
                .send(Intent::Share(ShareIntent::ExitFullscreen));
        }
    }
}

impl Render for ShareViewer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Calque sans action par-dessus la racine : il n'arrête aucun clic.
        div()
            .absolute()
            .inset_0()
            .children(self.surface.clone().map(|surface| InSlot {
                slot: self.slot.clone(),
                surface,
                child: None,
            }))
    }
}

/// Surface de l'image, placée au rectangle relevé par la vue d'appel au
/// même tour de dessin (la racine se place avant ce calque). Sans place
/// relevée (vue d'appel pas encore à jour), rien n'est peint.
struct InSlot {
    slot: VideoSlot,
    surface: Entity<VideoSurface>,
    child: Option<AnyElement>,
}

impl IntoElement for InSlot {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for InSlot {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child = self.slot.0.get().map(|place| {
            let mut child = div()
                .w(place.size.width)
                .h(place.size.height)
                .child(self.surface.clone())
                .into_any_element();
            child.prepaint_as_root(place.origin, place.size.into(), window, cx);
            child
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = &mut self.child {
            child.paint(window, cx);
        }
    }
}
