//! "Watch" and the place of the player in the call view (F530 to F535): the
//! buttons, in a strip under the banner, then the stage of someone who
//! watches: the small row of the webcams, if any, the player, the shares beside
//! it. Where each goes is the rule of `client-core` ([`stage_layout`]). The
//! player goes in front of everything drawn here, so nothing of ours is laid
//! over its place, which is only recorded ([`PlayerPlace`]) for the layer that
//! holds it ([`super::player_layer`]).

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

use disvoice_client_core::app::{
    CallView, MosaicShape, MosaicSizes, Neighbours, PlayerRoom, StageRoom, StageRow, TileRect,
    WatchActionView, WatchView, mosaic_tiles, stage_layout,
};
use disvoice_client_core::player::PlayerFrame;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, InteractiveElement as _, IntoElement, LayoutId, MouseButton,
    ParentElement as _, Pixels, SharedString, Stateful, StatefulInteractiveElement as _, Style,
    Styled as _, Window, div, relative, size,
};

use super::controls::{by_tab, chip};
use super::widgets::{caption, keep_focus};
use super::{Ctx, Pen, call_row, mosaic, playback, watch_notice};
use crate::playback_icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Where a window last laid the player, in the coordinates of the window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Laid {
    /// No stage in the page.
    #[default]
    Nowhere,
    /// A stage too small for it (F532).
    NoRoom,
    /// There.
    At(Bounds<Pixels>),
}

impl Laid {
    /// What the model is told of it.
    pub(crate) fn room(self) -> PlayerRoom {
        match self {
            Self::Nowhere => PlayerRoom::Unknown,
            Self::NoRoom => PlayerRoom::TooSmall,
            Self::At(_) => PlayerRoom::Enough,
        }
    }

    /// What the player is told of it.
    pub(crate) fn frame(self) -> Option<PlayerFrame> {
        match self {
            Self::Nowhere | Self::NoRoom => None,
            Self::At(Bounds { origin, size }) => Some(PlayerFrame {
                x: origin.x.into(),
                y: origin.y.into(),
                width: size.width.into(),
                height: size.height.into(),
            }),
        }
    }
}

/// The place of the player in a window, shared by what draws it there, which
/// records it, and the layer, which reads it in the same draw turn.
#[derive(Clone, Default)]
pub(crate) struct PlayerPlace(Rc<Cell<Laid>>);

impl PlayerPlace {
    /// Forgets it: the window is redrawn, perhaps without a stage.
    pub(crate) fn clear(&self) {
        self.0.set(Laid::Nowhere);
    }

    fn record(&self, laid: Laid) {
        self.0.set(laid);
    }

    pub(crate) fn get(&self) -> Laid {
        self.0.get()
    }
}

/// The strip under the banner: what I can do, then what to know. Always one
/// line, whatever it says: were its height to change, the player would gain
/// and lose its room in turn.
pub(crate) fn strip<'a>(view: &WatchView, ctx: impl Into<Pen<'a>>) -> Div {
    let ctx = ctx.into();
    let t = ctx.theme;
    let help = view.help.as_ref();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.md)
        .px(t.space.md)
        .pb(t.space.md)
        // A press in it leaves the keyboard where it is.
        .on_mouse_down(MouseButton::Left, keep_focus)
        // The middle of the smallest window is narrow: nothing goes past it.
        .overflow_hidden()
        .child(buttons(view, ctx))
        .children(view.note.as_ref().map(|text| note(text, ctx)))
        .children(help.map(|help| watch_notice::page_link("watch-help", help, ctx).flex_none()))
}

/// What I can do: for the video, then to another window (F535).
fn buttons(view: &WatchView, ctx: Pen) -> Div {
    let main = view.main.as_ref();
    let stop = view.stop.as_ref();
    div()
        .flex()
        .flex_none()
        .gap(ctx.theme.space.xs)
        .children(main.map(|main| action("watch-main", main, true, ctx)))
        .children(stop.map(|stop| action("watch-stop", stop, false, ctx)))
        .children(view.moves.iter().map(|to| {
            let shown = (to.label.clone(), to.intent());
            let id = format!("watch-{:?}", to.goes);
            playback::button(id, playback_icons::watch_move(to.goes), &shown, ctx)
        }))
}

/// Button; greyed, it does nothing and the keyboard goes past it.
fn action(id: &'static str, view: &WatchActionView, first: bool, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    let label = view.label.clone();
    let on_click = view.intent.clone();
    let on_click = on_click.map(|intent| ctx.intents.on_click_here(intent));
    let button = if on_click.is_some() {
        by_tab(chip(id, label, first, on_click, t), t)
    } else {
        chip(id, label, false, on_click, t).opacity(t.opacity.disabled)
    };
    button.flex_none()
}

/// Cut on its line; whole in its tooltip.
fn note(text: &str, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    caption(SharedString::from(text.to_owned()), t)
        .id("watch-note")
        .min_w_0()
        .truncate()
        .text_color(t.color.secondary)
        .tooltip(Tooltip::text(text.to_owned()))
}

/// The call view of someone who watches. `said`: read in the place of the
/// player as long as it is not there.
pub(crate) fn stage(call: &CallView, said: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let shares = call.mosaic.as_ref();
    let tiles = shares.map(|shares| &*shares.tiles).unwrap_or_default();
    let tiles = tiles.iter().map(|tile| mosaic::place(tile, ctx));
    let mine = shares.and_then(|shares| shares.mine.as_ref());
    let mine = mine.map(|tile| mosaic::place(tile, ctx).into_any_element());
    // Room for what the call bar says above its buttons (F445): it would be
    // hidden by the player.
    div().px(t.space.md).pb(t.space.x4l).child(Stage {
        row: call_row::render(call, ctx).map(IntoElement::into_any_element),
        under: under(said, t).into_any_element(),
        tiles: tiles.map(IntoElement::into_any_element).collect(),
        mine,
        shape: shares.map(|shares| shares.shape),
        sizes: mosaic::sizes(t),
        place: ctx.player_place.clone(),
    })
}

/// The stage of a window of its own: the player alone (F535).
pub(super) fn alone(said: &str, place: &PlayerPlace, t: &Theme) -> Div {
    div().child(Stage {
        row: None,
        under: under(said, t).into_any_element(),
        tiles: Vec::new(),
        mine: None,
        shape: None,
        sizes: MosaicSizes {
            gap: 0.,
            ..mosaic::sizes(t)
        },
        place: place.clone(),
    })
}

/// What is read in the place of the player as long as it is not there.
pub(super) fn under(said: &str, t: &Theme) -> Div {
    div()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .p(t.space.md)
        .bg(t.color.video)
        .text_center()
        .text_size(t.text.sm)
        .text_color(t.color.on_video)
        .child(SharedString::from(said.to_owned()))
}

/// Lays out its children by [`stage_layout`], in the room it gets.
struct Stage {
    /// The webcams; `None`: nobody films (F481).
    row: Option<AnyElement>,
    /// What is read in the place of the player.
    under: AnyElement,
    tiles: Vec<AnyElement>,
    /// My own share (F459).
    mine: Option<AnyElement>,
    /// The shares; `None`: the player is alone.
    shape: Option<MosaicShape>,
    sizes: MosaicSizes,
    place: PlayerPlace,
}

/// What a draw turn paints: only what had room.
#[derive(Default)]
struct Drawn {
    row: bool,
    under: bool,
    tiles: usize,
    mine: bool,
}

impl IntoElement for Stage {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Stage {
    /// Lays the shares in this part of the room.
    fn lay_shares(
        &mut self,
        others: TileRect,
        room: Bounds<Pixels>,
        (window, cx): (&mut Window, &mut App),
    ) -> (usize, bool) {
        let Some(shape) = self.shape else {
            return (0, false);
        };
        let (shares, mine) = mosaic_tiles(others, shape, self.sizes);
        let laid = (shares.len().min(self.tiles.len()), mine.is_some());
        let tiles = self.tiles.iter_mut().zip(shares);
        for (tile, rect) in tiles.chain(self.mine.iter_mut().zip(mine)) {
            let at = mosaic::in_window(room, rect);
            tile.prepaint_as_root(at.origin, at.size.into(), window, cx);
        }
        laid
    }
}

/// What is left of `room` under a row of this height.
fn below(room: Bounds<Pixels>, row: Pixels) -> Bounds<Pixels> {
    let row = row.min(room.size.height);
    let mut left = room;
    left.origin.y += row;
    left.size.height -= row;
    left
}

impl Element for Stage {
    type RequestLayoutState = ();
    type PrepaintState = Drawn;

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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        let width = AvailableSpace::Definite(bounds.size.width);
        let free = size(width, AvailableSpace::MaxContent);
        let row = self.row.as_mut();
        let row = row.map(|row| row.layout_as_root(free, window, cx).height);
        let room = StageRoom {
            size: (bounds.size.width.into(), bounds.size.height.into()),
            row: row.map(Pixels::into),
            gap: self.sizes.gap,
        };
        let neighbours = match self.shape {
            Some(_) => Neighbours::Videos,
            None => Neighbours::None,
        };
        let layout = stage_layout(room, neighbours);
        let mut drawn = Drawn {
            row: layout.row == StageRow::Drawn,
            ..Drawn::default()
        };
        if let Some(row) = self.row.as_mut().filter(|_| drawn.row) {
            row.prepaint_at(bounds.origin, window, cx);
        }
        let player = layout.player.map(|rect| mosaic::in_window(bounds, rect));
        self.place.record(player.map_or(Laid::NoRoom, Laid::At));
        // Without room for the player nor anything else to show, why is said
        // where it would be.
        let free = || {
            layout
                .others
                .is_none()
                .then(|| below(bounds, row.unwrap_or_default()))
        };
        if let Some(at) = player.or_else(free) {
            drawn.under = true;
            self.under
                .prepaint_as_root(at.origin, at.size.into(), window, cx);
        }
        if let Some(others) = layout.others {
            (drawn.tiles, drawn.mine) = self.lay_shares(others, bounds, (window, cx));
        }
        drawn
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        drawn: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let row = self.row.as_mut().filter(|_| drawn.row);
        let under = drawn.under.then_some(&mut self.under);
        let mine = self.mine.as_mut().filter(|_| drawn.mine);
        let tiles = self.tiles.iter_mut().take(drawn.tiles);
        for child in row.into_iter().chain(under).chain(tiles).chain(mine) {
            child.paint(window, cx);
        }
    }
}
