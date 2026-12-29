//! Page of a window of the YouTube player (F535), separate or in fullscreen:
//! the banner, the buttons, then the player alone. Nothing of ours goes over
//! it: its place is only recorded, for the layer that holds the player
//! ([`super::player_layer`]). The model opens and closes the window; here, we
//! give back to it the gestures: Escape, the close by the system, the moves.

use disvoice_client_core::app::{
    Intent, PlaybackIntent, PlayerWindowView, ViewerMove, WindowPlacement,
};
use disvoice_client_core::player::PlayerWindow;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, Styled as _, Subscription, WeakEntity, Window, canvas,
    div,
};

use super::player::{self, PlayerPlace};
use super::player_layer::PlayerLayer;
use super::system_bar::SystemBar;
use super::widgets::keep_focus;
use super::{Pen, playback, share_window};
use crate::intents::Intents;
use crate::keys::{Cancel, FocusNext, FocusPrevious};
use crate::theme;

/// Content of the window.
pub(super) struct PlayerPage {
    /// Which of the two this is.
    at: PlayerWindow,
    view: PlayerWindowView,
    intents: Intents,
    layer: WeakEntity<PlayerLayer>,
    place: PlayerPlace,
    focus: FocusHandle,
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
        self.view = view.clone();
        cx.notify();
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
        let pen = Pen {
            theme: &t,
            intents: &self.intents,
        };
        let view = &self.view;
        self.place.clear();
        let carries = PlayerWindow::from(view.place) == self.at;
        let stage = match view.watch.place.as_deref().filter(|_| carries) {
            Some(said) => player::alone(said, &self.place, &t),
            // Left behind fullscreen; or the buttons already say what is wrong.
            None if carries => player::under("", &t),
            None => player::under(&view.behind, &t),
        };
        let banner = playback::banner(&view.banner, "window", pen);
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
            .child(
                div()
                    .flex_none()
                    .p(t.space.md)
                    .on_mouse_down(MouseButton::Left, keep_focus)
                    .child(banner),
            )
            .child(player::strip(&view.watch, pen))
            .child(stage.flex_1().min_h_0())
            .child(laid.flex_none().size_0())
    }
}
