//! Webcam of someone over the screen they share (F482), the same in the call
//! view, in the window of the share and in fullscreen. `client-core` says where
//! it goes in the picture and from where it was dragged ([`BubbleRoom`]); here,
//! it is drawn and moved with the pointer.

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{
    BubblePlace, BubbleRoom, BubbleSizes, BubbleView, Intent, VideoId, VideoIntent, ViewerView,
};
use disvoice_client_core::i18n::ViewerLabel;
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, Size, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px,
};

use super::video::VideoSurface;
use super::video_tile::{self, Tile};
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::{self, Theme};

/// A bubble, ready to be drawn over the picture of its share.
pub(crate) struct Bubble {
    pub(crate) place: BubblePlace,
    /// Size of the picture of the share, once there is one.
    pub(crate) picture: Option<(u32, u32)>,
    /// The webcam, its buttons and what they need.
    pub(crate) tile: Tile,
    pub(crate) surface: Entity<VideoSurface>,
}

/// Drag in progress of the bubble of a webcam: only this one follows the
/// pointer. Nothing is drawn under the pointer.
#[derive(Clone)]
struct BubbleDrag {
    webcam: VideoId,
    /// Point of the bubble held, from its top left corner.
    held: Rc<Cell<Point<Pixels>>>,
}

impl Render for BubbleDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Makes the tile of a webcam follow the pointer. On the tile itself, whose
/// click it cancels: a move is not a click.
pub(super) fn draggable(tile: Stateful<Div>, webcam: VideoId) -> Stateful<Div> {
    let drag = BubbleDrag {
        webcam,
        held: Rc::default(),
    };
    tile.cursor_grab().on_drag(drag, |drag, held, _, cx| {
        drag.held.set(held);
        cx.new(|_| drag.clone())
    })
}

/// The picture of a share, which takes `room`, and its bubble over it.
pub(crate) fn over(picture: AnyElement, bubble: Option<Bubble>, room: Size<Pixels>) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(picture)
        .children(bubble.map(|bubble| layer(bubble, room)))
        .into_any_element()
}

/// The bubble in a room of this size, which it covers: a drag is followed all
/// over it.
fn layer(bubble: Bubble, room: Size<Pixels>) -> Div {
    let t = Rc::clone(&bubble.tile.theme);
    let within = BubbleRoom {
        room: (room.width.into(), room.height.into()),
        picture: bubble.picture,
        sizes: BubbleSizes {
            margin: t.space.lg.into(),
            least: t.viewer.bubble_min.into(),
            most: t.viewer.bubble_max.into(),
        },
    };
    let at = within.rect(bubble.place);
    let (webcam, intents) = (bubble.tile.view.viewer.video, bubble.tile.intents.clone());
    let size = gpui::size(px(at.width), px(at.height));
    let surface = bubble.surface.into_any_element();
    div()
        .absolute()
        .inset_0()
        .on_drag_move::<BubbleDrag>(move |event, _, cx| {
            let drag = event.drag(cx);
            if drag.webcam == webcam {
                let corner = event.event.position - event.bounds.origin - drag.held.get();
                let place = within.place_at((corner.x.into(), corner.y.into()));
                let moved = VideoIntent::MoveBubble(webcam.user, place);
                intents.send(Intent::Video(moved));
            }
        })
        .child(
            div()
                .absolute()
                .left(px(at.left))
                .top(px(at.top))
                .w(size.width)
                .h(size.height)
                // The picture under it is neither clicked nor hovered.
                .occlude()
                .bg(t.color.video)
                .child(wait(&bubble.tile, &t))
                .child(video_tile::render(&bubble.tile, Some(surface), size)),
        )
}

/// Said under the webcam until its first picture.
fn wait(tile: &Tile, t: &Theme) -> Div {
    let text = ViewerLabel::WaitingForImage.text(tile.view.viewer.lang);
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            caption(text, t)
                .text_color(t.color.on_video)
                .min_w_0()
                .truncate(),
        )
}

/// What a window that shows a single share keeps for its bubble.
pub(crate) struct WindowBubble {
    /// The webcam, as long as the bubble is there: shown by the window.
    pub(crate) surface: Option<Entity<VideoSurface>>,
    focus: FocusHandle,
    dragged: Rc<Cell<Option<VideoId>>>,
}

impl WindowBubble {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            surface: None,
            focus: cx.focus_handle(),
            dragged: Rc::default(),
        }
    }

    /// The bubble over the whole of its parent, where `share` is drawn.
    pub(crate) fn render(
        &self,
        viewer: &ViewerView,
        share: &Entity<VideoSurface>,
        intents: &Intents,
        window: &Window,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let view: &BubbleView = viewer.bubble.as_deref()?;
        let bubble = Bubble {
            place: view.place,
            picture: share.read(cx).picture_size(),
            surface: self.surface.clone()?,
            tile: Tile {
                view: view.tile.clone(),
                focused: self.focus.contains_focused(window, cx),
                focus: self.focus.clone(),
                dragged: Rc::clone(&self.dragged),
                dragging: cx.has_active_drag(),
                moves: true,
                intents: intents.clone(),
                theme: theme::current(cx),
            },
        };
        // The room is only known once the window is laid out.
        let placed = canvas(
            move |bounds, window, cx| {
                let mut layer = div()
                    .relative()
                    .size_full()
                    .child(layer(bubble, bounds.size))
                    .into_any_element();
                layer.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                layer
            },
            |_, mut layer, window, cx| layer.paint(window, cx),
        );
        Some(placed.absolute().inset_0())
    }
}
