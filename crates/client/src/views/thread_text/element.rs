//! One text of the thread (F560): drawn like GPUI's `StyledText`, at the
//! same size, with the selection under its glyphs and over its backgrounds.
//! It replaces `InteractiveText`, which opens a link the pointer only drags
//! over.
//!
//! GPUI measures messages it does not place, and asking a text for its lines
//! before that panics there: here the lines are kept once shaped, and the
//! rest of the thread only knows the texts really painted.

use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use disvoice_client_core::app::MessageId;
use gpui::{
    App, AvailableSpace, Bounds, ContentMask, CursorStyle, Element, ElementId, GlobalElementId,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, SharedString,
    Size, Style, TextRun, WhiteSpace, Window, WrappedLine, fill,
};

use super::inks::{inked, regions};
use super::{Painted, ThreadText};
use crate::text_input::rows::Rows;
use crate::theme::Theme;
use crate::views::rich_text::Target;

/// A text shaped at a width.
pub(super) struct Shaped {
    lines: Vec<WrappedLine>,
    font_size: Pixels,
    line_height: Pixels,
    wrap: Option<Pixels>,
    size: Size<Pixels>,
    rows: OnceCell<Rows>,
}

impl Shaped {
    /// Its visual lines, read from the glyphs the first time.
    pub(super) fn rows(&self) -> &Rows {
        self.rows
            .get_or_init(|| Rows::from_lines(&self.lines, self.line_height))
    }
}

/// A text of a message: a block, or an item of a list.
pub(crate) struct ThreadPart {
    message: MessageId,
    start: usize,
    text: SharedString,
    runs: Rc<[TextRun]>,
    backgrounds: Vec<(Range<usize>, Hsla)>,
    targets: Vec<(Range<usize>, Target)>,
    selected: Vec<Range<usize>>,
    /// Of the selected text.
    ink: Hsla,
    selection: Hsla,
    newline: Pixels,
    thread: ThreadText,
    shaped: Rc<RefCell<Option<Rc<Shaped>>>>,
}

impl ThreadPart {
    /// The text at `start` in the reference text of `message`; `hidden`: its
    /// parts that are neither highlighted nor copied.
    pub(crate) fn new(
        (message, start): (MessageId, usize),
        text: String,
        mut runs: Vec<TextRun>,
        hidden: &[Range<usize>],
        thread: &ThreadText,
        t: &Theme,
    ) -> Self {
        let selected = thread.highlighted(message, (start, text.len()), hidden);
        let backgrounds = take_backgrounds(&mut runs);
        Self {
            message,
            start,
            text: text.into(),
            runs: runs.into(),
            backgrounds,
            targets: Vec::new(),
            selected,
            ink: t.color.text,
            selection: t.color.selection,
            newline: t.space.xs,
            thread: thread.clone(),
            shaped: Rc::default(),
        }
    }

    /// Ranges that click.
    pub(crate) fn targets(mut self, targets: Vec<(Range<usize>, Target)>) -> Self {
        self.targets = targets;
        self
    }

    /// Selection and backgrounds, then the glyphs.
    fn paint_text(
        &self,
        shaped: &Shaped,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let quads = |range: &Range<usize>, newline| {
            shaped.rows().quads(range.clone(), bounds.origin, newline)
        };
        for (range, color) in &self.backgrounds {
            for quad in quads(range, Pixels::ZERO) {
                window.paint_quad(fill(quad, *color));
            }
        }
        for range in &self.selected {
            for quad in quads(range, self.newline) {
                window.paint_quad(fill(quad, self.selection));
            }
        }
        self.paint_glyphs(shaped, bounds, window, cx);
    }

    /// The glyphs, each in the ink of what it is on.
    fn paint_glyphs(
        &self,
        shaped: &Shaped,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = shaped.line_height;
        let outer = window.content_mask().bounds;
        let split = (!self.selected.is_empty())
            .then(|| regions(shaped.rows(), &self.selected, bounds.origin, outer))
            .flatten();
        let Some(split) = split else {
            return paint_lines(&shaped.lines, height, bounds, window, cx);
        };
        let runs = inked(&self.runs, self.ink);
        let lit = shape(&self.text, &runs, shaped.font_size, shaped.wrap, window);
        for (region, selected) in split {
            let lines = if selected { &lit } else { &shaped.lines };
            window.with_content_mask(Some(ContentMask { bounds: region }), |window| {
                paint_lines(lines, height, bounds, window, cx);
            });
        }
    }
}

fn shape(
    text: &SharedString,
    runs: &[TextRun],
    font_size: Pixels,
    wrap: Option<Pixels>,
    window: &Window,
) -> Vec<WrappedLine> {
    let system = window.text_system();
    match system.shape_text(text.clone(), font_size, runs, wrap, None) {
        Ok(lines) => lines.into_iter().collect(),
        Err(error) => {
            tracing::warn!("message shaping: {error}");
            Vec::new()
        }
    }
}

/// Paints the glyphs of the written lines that the content mask shows.
fn paint_lines(
    lines: &[WrappedLine],
    line_height: Pixels,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let align = window.text_style().text_align;
    let shown = window.content_mask().bounds;
    let mut origin = bounds.origin;
    for line in lines {
        let bottom = origin.y + line.size(line_height).height;
        // A glyph may go over its line, by less than another one.
        let near = origin.y - line_height < shown.bottom() && bottom + line_height > shown.top();
        if near && let Err(error) = line.paint(origin, line_height, align, Some(bounds), window, cx)
        {
            tracing::warn!("message drawing: {error}");
        }
        origin.y = bottom;
    }
}

/// Backgrounds of the runs, taken out of them: GPUI would paint them with
/// the glyphs, over the selection.
fn take_backgrounds(runs: &mut [TextRun]) -> Vec<(Range<usize>, Hsla)> {
    let mut backgrounds: Vec<(Range<usize>, Hsla)> = Vec::new();
    let mut start = 0;
    for run in runs {
        let range = start..start + run.len;
        start = range.end;
        let Some(color) = run.background_color.take() else {
            continue;
        };
        match backgrounds.last_mut() {
            Some((last, same)) if last.end == range.start && *same == color => last.end = range.end,
            Some(_) | None => backgrounds.push((range, color)),
        }
    }
    backgrounds
}

/// What placing the text prepares.
pub(crate) struct Placed {
    shaped: Rc<Shaped>,
    hitbox: Hitbox,
    /// Rectangles that click, over the text.
    links: Vec<(Hitbox, usize, Target)>,
}

impl IntoElement for ThreadPart {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for ThreadPart {
    type RequestLayoutState = ();
    type PrepaintState = Option<Placed>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let wraps = window.text_style().white_space == WhiteSpace::Normal;
        let (text, runs) = (self.text.clone(), Rc::clone(&self.runs));
        let line_height = window.line_height();
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        let kept = Rc::clone(&self.shaped);
        let id = window.request_measured_layout(Style::default(), move |known, room, window, _| {
            let width = known.width.or(match room.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
            });
            let wrap = width.filter(|_| wraps);
            if let Some(shaped) = kept.borrow().as_ref()
                && (wrap.is_none() || wrap == shaped.wrap)
            {
                return shaped.size;
            }
            let lines = shape(&text, &runs, font_size, wrap, window);
            let size = lines
                .iter()
                .fold(Size::default(), |size: Size<Pixels>, line| {
                    let line = line.size(line_height);
                    gpui::size(size.width.max(line.width).ceil(), size.height + line.height)
                });
            *kept.borrow_mut() = Some(Rc::new(Shaped {
                lines,
                font_size,
                line_height,
                wrap,
                size,
                rows: OnceCell::new(),
            }));
            size
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Option<Placed> {
        let shaped = self.shaped.borrow().clone()?;
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let mut links = Vec::new();
        for (range, target) in &self.targets {
            let quads = shaped
                .rows()
                .quads(range.clone(), bounds.origin, Pixels::ZERO);
            for quad in quads {
                let hitbox = window.insert_hitbox(quad, HitboxBehavior::Normal);
                links.push((hitbox, range.start, target.clone()));
            }
        }
        Some(Placed {
            shaped,
            hitbox,
            links,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        placed: &mut Option<Placed>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(placed) = placed.take() else {
            return;
        };
        window.set_cursor_style(CursorStyle::IBeam, &placed.hitbox);
        for (link, ..) in &placed.links {
            window.set_cursor_style(CursorStyle::PointingHand, link);
        }
        self.paint_text(&placed.shaped, bounds, window, cx);
        self.thread.painted(Painted {
            message: self.message,
            start: self.start,
            bounds,
            shaped: placed.shaped,
            targets: placed
                .links
                .into_iter()
                .map(|(hitbox, start, target)| (hitbox.bounds, start, target))
                .collect(),
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{black, font, white};

    use super::*;

    /// F560: the backgrounds leave the runs, joined where they touch, so
    /// that the selection is painted over them.
    #[test]
    fn backgrounds_are_taken_out_of_the_runs() {
        let run = |len, background_color| TextRun {
            len,
            font: font("a"),
            color: black(),
            background_color,
            underline: None,
            strikethrough: None,
        };
        let (red, light) = (gpui::red(), white());
        let mut runs = [
            run(2, None),
            run(3, Some(red)),
            run(1, Some(red)),
            run(2, Some(light)),
            run(4, None),
            run(1, Some(light)),
        ];
        let backgrounds = take_backgrounds(&mut runs);
        assert_eq!(backgrounds, [(2..6, red), (6..8, light), (12..13, light)]);
        assert!(runs.iter().all(|run| run.background_color.is_none()));
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), 13);
    }
}
