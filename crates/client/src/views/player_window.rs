//! Page of a window of the YouTube player (F535), separate or in fullscreen:
//! the player alone, then the bar under it, unless it left (F528). Nothing of
//! ours goes over the player: its place is only recorded, for the layer that
//! holds the player ([`super::player_layer`]). The model opens and closes the
//! window; here, we give back to it the gestures: Escape, the close by the
//! system, the moves.

use std::rc::Rc;

use disvoice_client_core::app::{
    Intent, PlaybackIntent, PlayerWindowView, ViewerMove, WindowPlacement,
};
use disvoice_client_core::player::{PlayerWindow, off_the_bar};
use disvoice_platform::window::SystemWindow;
use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Task, WeakEntity, Window, canvas, div,
};

use super::player::{self, PlayerPlace};
use super::player_layer::PlayerLayer;
use super::system_bar::SystemBar;
use super::video_bar::{self, Hints, Part};
use super::viewer::READ_EVERY;
use super::{Pen, share_window};
use crate::intents::Intents;
use crate::keys::{Cancel, FocusNext, FocusPrevious};
use crate::theme::{self, Theme};

/// Content of the window.
pub(super) struct PlayerPage {
    /// Which of the two this is.
    at: PlayerWindow,
    view: PlayerWindowView,
    intents: Intents,
    layer: WeakEntity<PlayerLayer>,
    place: PlayerPlace,
    focus: FocusHandle,
    /// Part of the bar under the pointer: its text is written there, a tooltip
    /// would be over the video.
    under: Option<Part>,
    /// Reads where the mouse is as long as it is on a part: GPUI is not told
    /// that it goes on the video, nor always that it leaves the window.
    leaving: Option<Task<()>>,
    /// This window for the system.
    system: Option<SystemWindow>,
    /// Where it opened, until it moves: a place the user did not choose is not
    /// kept.
    opened_at: Option<WindowPlacement>,
    /// Its title bar follows the theme.
    _bar: Entity<SystemBar>,
    _bounds: Subscription,
    /// A button that had the keyboard is gone: the page takes it back, or
    /// Escape would reach nobody.
    _focus: Subscription,
}

impl PlayerPage {
    /// For [`App::open_window`].
    pub(super) fn open(
        at: PlayerWindow,
        (view, intents, layer): (PlayerWindowView, Intents, WeakEntity<PlayerLayer>),
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            window.focus(&focus);
            // The model has it closed, once the player is out of it.
            let closing = intents.clone();
            window.on_window_should_close(cx, move |_, _| {
                closing.send(Intent::Playback(closed_by_system(at)));
                false
            });
            Self {
                at,
                view,
                intents,
                layer,
                place: PlayerPlace::default(),
                focus,
                under: None,
                leaving: None,
                system: SystemWindow::of(window),
                opened_at: share_window::placement_of(window, cx),
                _bar: SystemBar::new(window, cx),
                _bounds: cx.observe_window_bounds(window, |page: &mut Self, window, cx| {
                    page.moved(window, cx);
                }),
                _focus: cx.on_focus_lost(window, |page: &mut Self, window, _| {
                    window.focus(&page.focus);
                }),
            }
        })
    }

    /// New state of the video.
    pub(super) fn set(
        &mut self,
        view: &PlayerWindowView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *view == self.view {
            return;
        }
        if view.title != self.view.title {
            window.set_window_title(&view.title);
        }
        let same = view.looks_like(&self.view, self.at);
        self.view = view.clone();
        if !same {
            cx.notify();
        }
    }

    fn moved(&mut self, window: &Window, cx: &App) {
        let placement = share_window::placement_of(window, cx);
        if self.at != PlayerWindow::Separate || placement == self.opened_at {
            return;
        }
        if let Some(placement) = placement {
            self.opened_at = None;
            self.intents.send(Intent::PlacePlayerWindow(placement));
        }
    }

    /// F528: a key brings the bar of the fullscreen back.
    fn key(&self) {
        if self.at == PlayerWindow::Fullscreen {
            let pressed = PlaybackIntent::FullscreenKey;
            self.intents.send(Intent::Playback(pressed));
        }
    }

    /// The pointer came on a part of the bar, or left it.
    fn hovered(&mut self, part: Part, on: bool, cx: &mut Context<Self>) {
        let under = video_bar::hover(self.under, part, on);
        if under == self.under {
            return;
        }
        if self.under.is_none() {
            self.leaving = Some(cx.spawn(async move |page, cx| {
                loop {
                    cx.background_executor().timer(READ_EVERY).await;
                    let there = page.update(cx, |page, cx| page.still_there(cx));
                    if !there.is_ok_and(|there| there) {
                        break;
                    }
                }
            }));
        }
        self.under = under;
        cx.notify();
    }

    /// Is the mouse still on a part of the bar? Off it, nothing is under it.
    fn still_there(&mut self, cx: &mut Context<Self>) -> bool {
        let seen = self.system.as_ref().and_then(SystemWindow::pointer);
        let frame = self.place.get().frame();
        if self.under.is_some() && seen.is_some_and(|seen| off_the_bar(seen, frame)) {
            self.under = None;
            cx.notify();
        }
        self.under.is_some()
    }

    /// The bar, unless it left. What went from under the pointer is told by
    /// nobody: it is forgotten here.
    fn bar(&mut self, t: &Theme, cx: &Context<Self>) -> Option<Div> {
        let bar = self.view.video_bar(self.at);
        let there = |part: &Part| bar.is_some_and(|bar| video_bar::text_of(bar, *part).is_some());
        self.under = self.under.filter(there);
        let page = cx.weak_entity();
        let hints = Hints::Written {
            under: self.under,
            tell: Rc::new(move |part, on, cx| {
                let _ = page.update(cx, |page, cx| page.hovered(part, on, cx));
            }),
        };
        let pen = Pen {
            theme: t,
            intents: &self.intents,
        };
        bar.map(|bar| video_bar::in_window(bar, &hints, pen))
    }

    fn escape(&self) {
        if self.at == PlayerWindow::Fullscreen {
            let left = PlaybackIntent::Move(ViewerMove::ExitFullscreen);
            self.intents.send(Intent::Playback(left));
        }
    }
}

/// Closing the separate window is no longer watching: nothing of the video
/// stays, "Bring back" being there for the call. Closing fullscreen leaves it.
pub(super) fn closed_by_system(at: PlayerWindow) -> PlaybackIntent {
    match at {
        PlayerWindow::Fullscreen => PlaybackIntent::Move(ViewerMove::ExitFullscreen),
        PlayerWindow::Separate | PlayerWindow::Main => PlaybackIntent::Stop,
    }
}

impl Render for PlayerPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let bar = self.bar(&t, cx);
        let view = &self.view;
        self.place.clear();
        let carries = PlayerWindow::from(view.place) == self.at;
        let stage = match view.watch.place.as_deref().filter(|_| carries) {
            Some(said) => player::alone(said, &self.place, &t),
            // Left behind fullscreen; or the bar already says what is wrong.
            None if carries => player::under("", &t),
            None => player::under(&view.behind, &t),
        };
        // Drawn last: the place is then recorded.
        let (layer, place, at) = (self.layer.clone(), self.place.clone(), self.at);
        let laid = canvas(
            move |_, window, cx| {
                window.defer(cx, move |_, cx| {
                    let _ = layer.update(cx, |layer, _| layer.follow(at, place.get()));
                });
            },
            |_, _, _, _| {},
        );
        div()
            .id("player-window")
            .track_focus(&self.focus)
            .on_action(cx.listener(|page, _: &Cancel, _, _| page.escape()))
            // Before the progress bar, which keeps its arrows; a key bound to an
            // action does not come here.
            .capture_key_down(cx.listener(|page, _, _, _| page.key()))
            .on_action(cx.listener(|page, _: &FocusNext, window, _| {
                page.key();
                window.focus_next();
            }))
            .on_action(cx.listener(|page, _: &FocusPrevious, window, _| {
                page.key();
                window.focus_prev();
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(t.color.background)
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(stage.flex_1().min_h_0())
            .children(bar)
            .child(laid.flex_none().size_0())
    }
}
