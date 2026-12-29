//! The bar under the video (F528), at the bottom of the call view before
//! "Watch" as after, and in the windows of the player (F535). It has a strip of
//! its own and never goes over the video. Its form comes from its width, its
//! height from its form alone: nothing it says takes room from the player. What
//! each person may do is already sorted out by `client-core`; the buttons are
//! in [`parts`].

mod parts;

use std::panic::Location;

use disvoice_client_core::app::{BarLine, VideoBar};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, InteractiveElement as _, IntoElement, LayoutId, MouseButton,
    ParentElement as _, Pixels, SharedString, Stateful, Style, Styled as _, Window, div, relative,
    size,
};

use super::playing::pictogram;
use super::slider;
use super::widgets::{caption, card_surface, keep_focus, one_line};
use super::{Ctx, Pen};
use crate::theme::{BarForm, BarSizes, VideoBarSizes};
pub(super) use parts::{Hints, Part, hover, text_of};
use parts::{mine, shared};

/// In the call view, always at the same place. Room is left under it for what
/// the call bar says above its buttons (F445).
pub(super) fn in_call(bar: VideoBar, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex_none()
        .px(t.space.md)
        .pt(t.space.md)
        .pb(t.space.x4l)
        .child(render(bar, &Hints::Floating, ctx.into()))
}

/// In a window of the player.
pub(super) fn in_window(bar: VideoBar, hints: &Hints, pen: Pen) -> Div {
    div()
        .flex_none()
        .p(pen.theme.space.md)
        .child(render(bar, hints, pen))
}

fn render(bar: VideoBar, hints: &Hints, ctx: Pen) -> Div {
    let t = ctx.theme;
    let form = |form| {
        let drawing = Drawing {
            bar,
            hints,
            form,
            sizes: t.video_bar.of(form),
            ctx,
        };
        drawing.card().into_any_element()
    };
    div()
        // A press in it leaves the keyboard where it is.
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(Forms {
            wide: form(BarForm::Wide),
            narrow: form(BarForm::Narrow),
            sizes: t.video_bar.clone(),
            border: t.size.border,
        })
}

/// What draws one form of the bar.
#[derive(Clone, Copy)]
struct Drawing<'a> {
    bar: VideoBar<'a>,
    hints: &'a Hints,
    form: BarForm,
    sizes: &'a BarSizes,
    ctx: Pen<'a>,
}

impl Drawing<'_> {
    fn card(self) -> Div {
        let (t, sizes) = (self.ctx.theme, self.sizes);
        let row = || div().flex().flex_none().items_center().gap(sizes.gap);
        let card = card_surface(t)
            .rounded(t.radius.xl)
            .flex()
            .flex_col()
            .size_full()
            .gap(sizes.lines)
            .px(sizes.pad.0)
            .py(sizes.pad.1);
        let card = match self.form {
            BarForm::Wide => card.child(
                row()
                    .h(sizes.texts)
                    .child(self.texts())
                    .child(shared(self))
                    .child(
                        div()
                            .flex_none()
                            .w(t.size.border)
                            .h(t.size.line)
                            .mx(t.space.xs)
                            .bg(t.color.border_strong),
                    )
                    .children(parts::main(self))
                    .children(parts::help(self))
                    .child(mine(self)),
            ),
            BarForm::Narrow => card
                .child(
                    row()
                        .h(sizes.texts)
                        .child(self.texts())
                        .children(parts::help(self))
                        .children(parts::main(self)),
                )
                .child(
                    row()
                        .h(sizes.button)
                        .justify_between()
                        .child(shared(self))
                        .child(mine(self)),
                ),
        };
        card.child(self.progress())
    }

    /// Pictogram, title, then who asked for it and the state, or what to know;
    /// in the windows of the player, what the pointer is on takes their place.
    fn texts(self) -> Stateful<Div> {
        let t = self.ctx.theme;
        let written = self.hints.written(self.bar);
        let said = match (written, self.form) {
            (Some(text), BarForm::Wide) => div()
                .whitespace_normal()
                .text_size(t.text.sm)
                .child(SharedString::from(text)),
            (Some(text), BarForm::Narrow) => one_line(text).text_size(t.text.sm),
            (None, form) => self.title_and_line(form),
        };
        let texts = div()
            .id("video-texts")
            .flex()
            .flex_1()
            .items_center()
            .gap(t.space.sm)
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(pictogram(&self.bar.banner.playing, t))
            .child(said.flex_1().min_w_0().text_color(t.color.text));
        self.hints.on(texts, Part::Texts, self.bar)
    }

    fn title_and_line(self, form: BarForm) -> Div {
        let t = self.ctx.theme;
        let title = || {
            one_line(self.bar.banner.playing.title.clone())
                .text_size(t.text.sm)
                .font_weight(t.weight.semibold)
        };
        let small = |text: &str| one_line(text.to_owned()).text_size(t.text.caption);
        let state = |state: &str| {
            caption(state.to_owned(), t)
                .flex_none()
                .text_color(t.color.accent_text)
        };
        match (form, self.bar.line()) {
            (BarForm::Wide, BarLine::Said(note)) => div()
                .child(title())
                .child(small(note).text_color(t.color.accent_text)),
            // The one line says what to do; the title is under the pointer.
            (BarForm::Narrow, BarLine::Said(note)) => small(note).text_color(t.color.accent_text),
            (
                BarForm::Wide,
                BarLine::Usual {
                    state: now,
                    requester,
                },
            ) => div().child(title()).child(
                div()
                    .flex()
                    .gap(t.space.sm)
                    .children(now.map(state))
                    .child(small(requester).text_color(t.color.muted)),
            ),
            (
                BarForm::Narrow,
                BarLine::Usual {
                    state: now,
                    requester,
                },
            ) => div()
                .flex()
                .items_center()
                .gap(t.space.sm)
                .child(title())
                .child(small(requester).text_color(t.color.muted))
                .children(now.map(state)),
        }
    }

    /// Time elapsed, the bar, to be moved or only read, the length.
    fn progress(self) -> Div {
        let t = self.ctx.theme;
        let banner = self.bar.banner;
        let bar = banner.progress.as_ref().map(|view| {
            let id = "video-position";
            let drawn = if view.movable {
                slider::reachable(&view.slider, id, self.ctx.intents, t)
            } else {
                slider::still(&view.slider, id, t)
            };
            let drawn = drawn.flex_1().min_w_0();
            self.hints.on(drawn, Part::Progress, self.bar)
        });
        let length = banner.time.length.clone();
        let elapsed = match &length {
            // "1:02:03".
            Some(length) if length.len() > "59:59".len() => t.video_bar.time.1,
            Some(_) | None => t.video_bar.time.0,
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(self.sizes.progress)
            .gap(t.space.md)
            .child(
                caption(banner.time.elapsed.clone(), t)
                    .flex_none()
                    .min_w(elapsed),
            )
            .children(bar)
            .children(length.map(|length| caption(length, t).flex_none()))
    }
}

/// The two forms of the bar: the one its width gives is laid and drawn.
struct Forms {
    wide: AnyElement,
    narrow: AnyElement,
    sizes: VideoBarSizes,
    border: Pixels,
}

impl Forms {
    fn drawn(&mut self, form: BarForm) -> &mut AnyElement {
        match form {
            BarForm::Wide => &mut self.wide,
            BarForm::Narrow => &mut self.narrow,
        }
    }
}

impl IntoElement for Forms {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Forms {
    type RequestLayoutState = ();
    type PrepaintState = BarForm;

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
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let (sizes, border) = (self.sizes.clone(), self.border);
        let layout = window.request_measured_layout(style, move |known, room, _, _| {
            let width = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent | AvailableSpace::MaxContent => Pixels::ZERO,
            });
            size(width, sizes.height(sizes.form(width), border))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> BarForm {
        let form = self.sizes.form(bounds.size.width);
        self.drawn(form)
            .prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
        form
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        form: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.drawn(*form).paint(window, cx);
    }
}
