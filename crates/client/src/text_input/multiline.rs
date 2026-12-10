//! Multi-line variant of the field (composer, F197): the
//! text wraps at the field width, which grows up to
//! [`COMPOSER_LINES`] lines then scrolls. Up and down arrows, clicks and
//! selection go through the visual lines of [`Rows`].
//!
//! The kept layout is that of the text it shaped: if
//! two keys arrive before a draw, the second reshapes the text
//! instead of reading a stale layout.

use disvoice_client_core::app::COMPOSER_LINES;
use std::ops::Range;

use gpui::{
    Bounds, Context, Font, Hsla, Pixels, Point, ScrollWheelEvent, TextRun, Window, WrappedLine,
    point,
};

use disvoice_client_core::app::TextField;

use super::TextInput;
use super::rows::{Direction, Rows};

/// Arrow alone, or with Shift to extend the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Extend {
    Move,
    Select,
}

/// Font, size and width of the last draw: what is needed to reshape the text
/// between two draws.
#[derive(Clone)]
pub(super) struct Shaping {
    font: Font,
    font_size: Pixels,
    pub(super) color: Hsla,
    pub(super) line_height: Pixels,
    width: Pixels,
}

/// Visual lines of a text, and that text.
#[derive(Default)]
pub(super) struct Laid {
    pub(super) text: String,
    pub(super) rows: Rows,
}

/// State specific to the multi-line variant.
#[derive(Default)]
pub(super) struct Lines {
    pub(super) shaping: Option<Shaping>,
    pub(super) laid: Option<Laid>,
    /// Origin of the text in the window, scroll included.
    pub(super) origin: Point<Pixels>,
    pub(super) scroll_y: Pixels,
    /// Bring the caret back into the visible area at the next draw.
    pub(super) autoscroll: bool,
    /// Target x of successive up and down arrows.
    goal_x: Option<Pixels>,
}

impl Lines {
    /// After any edit or any move other than vertical.
    pub(super) fn changed(&mut self) {
        self.goal_x = None;
        self.autoscroll = true;
    }
}

impl TextInput {
    /// Visual lines of the current text (see the module header);
    /// `None` before the first draw.
    fn rows(&mut self, window: &mut Window) -> Option<&Rows> {
        let shaping = self.lines.shaping.clone()?;
        let text = self.state.text();
        if self
            .lines
            .laid
            .as_ref()
            .is_none_or(|laid| laid.text != text)
        {
            self.lines.laid = Some(Laid {
                text: text.to_owned(),
                rows: plain_rows(text, &shaping, window),
            });
        }
        self.lines.laid.as_ref().map(|laid| &laid.rows)
    }

    /// Position of the text under a point of the window.
    pub(super) fn index_at_point(&mut self, position: Point<Pixels>, window: &mut Window) -> usize {
        let origin = self.lines.origin;
        self.rows(window)
            .map_or(0, |rows| rows.index_at(position - origin))
    }

    /// Corners, in the window, of a range of the text (input methods).
    pub(super) fn range_bounds(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
    ) -> Option<Bounds<Pixels>> {
        let origin = self.lines.origin;
        let rows = self.rows(window)?;
        let start = rows.position(range.start);
        let end = rows.position(range.end);
        Some(Bounds::from_corners(
            origin + start,
            origin + point(end.x.max(start.x), end.y + rows.line_height()),
        ))
    }

    /// Up or down arrow, with Shift to extend the selection; the target
    /// column is kept from one arrow to the next.
    pub(super) fn vertical(
        &mut self,
        direction: Direction,
        extend: Extend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.state.cursor();
        let goal_x = self.lines.goal_x;
        let Some(rows) = self.rows(window) else {
            return;
        };
        let goal = goal_x.unwrap_or_else(|| rows.position(cursor).x);
        let Some(target) = rows.vertical(cursor, goal, direction) else {
            return;
        };
        self.change(cx, |state| match extend {
            Extend::Select => state.select_to(target),
            Extend::Move => state.move_to(target),
        });
        self.lines.goal_x = Some(goal);
    }

    /// Wheel: scrolls the text, bounded at the next draw.
    pub(super) fn scroll(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shaping) = &self.lines.shaping else {
            return;
        };
        let delta = event.delta.pixel_delta(shaping.line_height).y;
        self.lines.scroll_y = (self.lines.scroll_y - delta).max(Pixels::ZERO);
        cx.notify();
    }
}

/// Where an up or down arrow goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowTarget {
    /// To the proposed nicknames list (F113), which walks it.
    List,
    /// To the caret, which changes line (F197).
    Cursor,
}

/// Up or down arrow: to the nicknames list if it is open or if
/// the field fits on one line, otherwise to the caret.
pub(super) fn arrow_target(multiline: bool, list_open: bool) -> ArrowTarget {
    if multiline && !list_open {
        ArrowTarget::Cursor
    } else {
        ArrowTarget::List
    }
}

/// Shift+Enter (F197): a line break in place of the selection.
pub(super) fn newline(state: &mut TextField) {
    state.replace(None, "\n");
}

/// Lines visible for `rows` lines of text: the field grows up to
/// [`COMPOSER_LINES`], then scrolls (F197).
pub(super) fn visible_rows(rows: usize) -> usize {
    rows.clamp(1, COMPOSER_LINES)
}

/// Scroll: brought back so that the caret (y `caret`, if it must be
/// followed) is visible, then bounded to the text.
pub(super) fn scrolled(
    current: Pixels,
    caret: Option<Pixels>,
    content: Pixels,
    visible: Pixels,
    line_height: Pixels,
) -> Pixels {
    let followed = match caret {
        Some(caret) if caret < current => caret,
        Some(caret) if caret + line_height > current + visible => caret + line_height - visible,
        Some(_) | None => current,
    };
    followed.clamp(Pixels::ZERO, (content - visible).max(Pixels::ZERO))
}

/// Font and sizes of the text to draw, for width `width`.
pub(super) fn shaping(window: &Window, width: Pixels) -> Shaping {
    let style = window.text_style();
    Shaping {
        font: style.font(),
        font_size: style.font_size.to_pixels(window.rem_size()),
        color: style.color,
        line_height: window.line_height(),
        width,
    }
}

pub(super) fn plain_run(text: &str, shaping: &Shaping, color: Hsla) -> TextRun {
    TextRun {
        len: text.len(),
        font: shaping.font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Visual lines of the text written in a single color.
pub(super) fn plain_rows(text: &str, shaping: &Shaping, window: &Window) -> Rows {
    let run = plain_run(text, shaping, shaping.color);
    Rows::from_lines(&shape(text, &[run], shaping, window), shaping.line_height)
}

/// Written lines shaped and wrapped; none if shaping
/// fails (the field then stays usable, without drawing the text).
pub(super) fn shape(
    text: &str,
    runs: &[TextRun],
    shaping: &Shaping,
    window: &Window,
) -> Vec<WrappedLine> {
    match window.text_system().shape_text(
        text.to_owned().into(),
        shaping.font_size,
        runs,
        Some(shaping.width),
        None,
    ) {
        Ok(lines) => lines.into_iter().collect(),
        Err(error) => {
            tracing::warn!("composer shaping: {error}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// F113, F197: the arrows go to the nicknames list when it is
    /// open, and always in a single-line field; otherwise to the caret.
    #[test]
    fn arrows_go_to_the_list_when_it_is_open() {
        assert_eq!(arrow_target(true, false), ArrowTarget::Cursor);
        assert_eq!(arrow_target(true, true), ArrowTarget::List);
        assert_eq!(arrow_target(false, false), ArrowTarget::List);
        assert_eq!(arrow_target(false, true), ArrowTarget::List);
    }

    /// F197: Shift+Enter inserts a line break at the caret, or in place
    /// of the selection.
    #[test]
    fn newline_inserts_a_line_break() {
        let mut state = TextField::multiline(Some(2000));
        state.set_text("ab");
        state.move_to(1);
        newline(&mut state);
        assert_eq!((state.text(), state.cursor()), ("a\nb", 2));
        state.move_to(0);
        state.select_to(1);
        newline(&mut state);
        assert_eq!((state.text(), state.cursor()), ("\n\nb", 1));
    }

    /// F197: at least one line, at most eight.
    #[test]
    fn the_field_grows_up_to_eight_lines() {
        assert_eq!(visible_rows(0), 1);
        assert_eq!(visible_rows(3), 3);
        assert_eq!(visible_rows(8), 8);
        assert_eq!(visible_rows(40), 8);
    }

    /// F197: beyond eight lines, the text scrolls to keep the
    /// caret visible, bounded to the text.
    #[test]
    fn scrolling_follows_the_cursor() {
        let (line, visible, content) = (px(20.), px(160.), px(800.));
        // Caret on the tenth line: scrolled by two lines.
        assert_eq!(
            scrolled(Pixels::ZERO, Some(px(180.)), content, visible, line),
            px(40.)
        );
        // Caret moved up above: scrolled up to it.
        assert_eq!(
            scrolled(px(300.), Some(px(100.)), content, visible, line),
            px(100.)
        );
        // Without a caret to follow (wheel): bounded to the text.
        assert_eq!(scrolled(px(900.), None, content, visible, line), px(640.));
        assert_eq!(
            scrolled(px(50.), None, px(100.), visible, line),
            Pixels::ZERO
        );
    }
}
