//! Text of one line that slides to its end while the pointer is on its row, if
//! it does not fit (F567). When it moves, and when to draw again, is decided by
//! [`TitleScroll`]. The pointer is read at each draw: GPUI tells of it only when
//! it moves, and the wheel changes the row under a still one.
//!
//! A draw is that of the whole view: the only timer is that of the title that
//! slides, and it goes with it.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use disvoice_client_core::app::{TitlePlace, TitleScene, TitleScroll};
use disvoice_client_core::desktop::MotionPreference;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, EntityId, GlobalElementId,
    HitboxBehavior, HitboxId, InspectorElementId, IntoElement, LayoutId, MouseExitEvent,
    MouseMoveEvent, Pixels, SharedString, Task, Window, point,
};

use super::one_line::{Laid, single};

/// The pointer, for the rows of a list: has it left the window? GPUI keeps the
/// last place it had there.
#[derive(Clone, Default)]
pub(crate) struct Pointer {
    left: Rc<Cell<bool>>,
}

/// A row, and whether the pointer is on it once it is laid out.
#[derive(Clone)]
pub(crate) struct PointedRow {
    pointer: Pointer,
    row: Rc<Cell<Option<HitboxId>>>,
}

impl Pointer {
    /// `column`, drawn with or without rows, where the pointer is followed. The
    /// rows are told after it.
    pub(crate) fn around(&self, column: impl IntoElement + 'static) -> Zone {
        Zone {
            inside: column.into_any_element(),
            place: Rc::default(),
            pointer: Some(self.clone()),
        }
    }

    fn follow(&self, window: &mut Window) {
        let left = Rc::clone(&self.left);
        window.on_mouse_event(move |_: &MouseMoveEvent, _, _, _| left.set(false));
        let left = Rc::clone(&self.left);
        window.on_mouse_event(move |_: &MouseExitEvent, _, _, _| left.set(true));
    }
}

impl PointedRow {
    pub(crate) fn new(pointer: &Pointer) -> Self {
        Self {
            pointer: pointer.clone(),
            row: Rc::default(),
        }
    }

    /// `row`, whose whole place counts.
    pub(crate) fn around(self, row: impl IntoElement) -> Zone {
        Zone {
            inside: row.into_any_element(),
            place: self.row,
            pointer: None,
        }
    }

    /// Nothing is pointed at from outside the window; on macOS, nor in one that
    /// is not the active one, as GPUI has it.
    fn pointed(&self, window: &Window) -> bool {
        !self.pointer.left.get()
            && window.is_window_hovered()
            && self.row.get().is_some_and(|row| row.is_hovered(window))
    }
}

/// What it holds, drawn as it is: a row, its place told to its title, or the
/// column.
pub(crate) struct Zone {
    inside: AnyElement,
    place: Rc<Cell<Option<HitboxId>>>,
    /// To be followed: once for all the rows.
    pointer: Option<Pointer>,
}

impl IntoElement for Zone {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Zone {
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
        (self.inside.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Under all that it holds: it takes nothing from its buttons.
        let place = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.place.set(Some(place.id));
        self.inside.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        (): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Listeners are called in the order of their elements.
        if let Some(pointer) = &self.pointer {
            pointer.follow(window);
        }
        self.inside.paint(window, cx);
    }
}

/// Text of one line, cut by an ellipsis where there is no room, and which slides
/// while its row is pointed at. In a box that gives it its style.
pub(crate) struct SlidingLine {
    id: ElementId,
    text: SharedString,
    row: PointedRow,
    motion: MotionPreference,
    cut: Rc<Cell<bool>>,
}

impl SlidingLine {
    /// `id` is that of the item, not of its rank: its movement goes with it.
    pub(crate) fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        row: &PointedRow,
        motion: MotionPreference,
    ) -> Self {
        Self {
            id: id.into(),
            text: single(text.into()),
            row: row.clone(),
            motion,
            cut: Rc::default(),
        }
    }

    /// Does the text lack room? Known once it is drawn.
    pub(crate) fn cut(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.cut)
    }

    /// Draws again as soon as the pointer comes on the row or leaves it.
    fn follow_pointer(&self, drawn: bool, window: &mut Window) {
        let view = window.current_view();
        let row = self.row.clone();
        window.on_mouse_event(move |_: &MouseMoveEvent, _, window, cx| {
            if row.pointed(window) != drawn {
                cx.notify(view);
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
            if drawn {
                cx.notify(view);
            }
        });
    }

    /// Where the title is now; the next draw is asked for if it moves.
    fn place(
        &self,
        id: &GlobalElementId,
        scene: TitleScene,
        window: &mut Window,
        cx: &App,
    ) -> TitlePlace {
        let (now, view) = (cx.background_executor().now(), window.current_view());
        window.with_element_state(id, |moving: Option<Moving>, _| {
            let mut scroll = moving.unwrap_or_default().scroll;
            let frame = scroll.frame(now, scene);
            let wake = frame.redraw_in.map(|delay| wake(delay, view, cx));
            let moving = Moving {
                scroll,
                _wake: wake,
            };
            (frame.place, moving)
        })
    }
}

/// Movement of a title, and the draw it waits for.
#[derive(Default)]
struct Moving {
    scroll: TitleScroll,
    _wake: Option<Task<()>>,
}

/// Draws `view` again after `delay`, unless dropped before.
fn wake(delay: Duration, view: EntityId, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        // The application is closing: nothing to draw.
        let _ = cx.update(|cx| cx.notify(view));
    })
}

/// Is the start of the text on the right (Arabic, Hebrew)? `glyphs`: the byte
/// each comes from, and where it is in the `width` of the line.
fn starts_on_the_right(glyphs: impl Iterator<Item = (usize, Pixels)>, width: Pixels) -> bool {
    glyphs
        .min_by_key(|(byte, _)| *byte)
        .is_some_and(|(_, x)| x > width / 2.)
}

impl IntoElement for SlidingLine {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SlidingLine {
    type RequestLayoutState = Laid;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
        Laid::request(&self.text, window, cx)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        (): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let whole = laid.shaped(self.text.clone(), window);
        let overflow = Laid::overflow(&whole, bounds.size.width);
        self.cut.set(overflow > Pixels::ZERO);
        let scene = TitleScene {
            overflow: overflow.into(),
            pointed: self.row.pointed(window),
            dragging: cx.has_active_drag(),
            motion: self.motion,
        };
        if scene.can_slide() {
            self.follow_pointer(scene.pointed, window);
        }
        let place = id.map_or(TitlePlace::AtRest, |id| self.place(id, scene, window, cx));
        match place {
            TitlePlace::AtRest => {
                let line = laid.fitted(self.text.clone(), bounds.size.width, window);
                laid.draw(&line, bounds.origin, window, cx);
            }
            TitlePlace::Slid(by) => {
                let by = Pixels::from(by);
                let glyphs = whole.runs.iter().flat_map(|run| &run.glyphs);
                let glyphs = glyphs.map(|glyph| (glyph.index, glyph.position.x));
                let right = starts_on_the_right(glyphs, whole.width);
                let shift = if right { overflow - by } else { by };
                let origin = bounds.origin - point(shift, Pixels::ZERO);
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    laid.draw(&whole, origin, window, cx);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// F567: a title in Arabic starts on the right, and slides from there.
    #[test]
    fn the_start_of_a_title_is_where_it_is_read_from() {
        let line = |bytes: [usize; 3]| {
            let glyphs = bytes.into_iter().zip([px(0.), px(10.), px(20.)]);
            starts_on_the_right(glyphs, px(30.))
        };
        assert!(!line([0, 1, 2]));
        assert!(line([4, 2, 0]));
        assert!(!starts_on_the_right([].into_iter(), px(0.)));
    }
}
