//! Text of one line, whole or cut by an ellipsis at the width it is really
//! given (F495, F504). GPUI cannot be asked for it: it measures a text before
//! its width is known. With `truncate` the first cut is kept; with
//! `line_clamp` and `text_ellipsis` the cut of one measure shortens the style
//! runs of the next, which then draws a few letters only, or panics in the
//! middle of an accented one.

use std::panic::Location;

use gpui::{
    App, Bounds, Div, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, ParentElement as _, Pixels, Point, ShapedLine, SharedString, Style, Styled as _,
    TextStyle, Window, div, relative,
};

const ELLIPSIS: &str = "\u{2026}";

/// `text` on one line, cut by an ellipsis where there is no room. The style of
/// the text is given to the box returned, which may shrink to nothing.
pub(crate) fn one_line(text: impl Into<SharedString>) -> Div {
    div().min_w_0().child(Line {
        text: single(text.into()),
    })
}

/// A line has no line break: each becomes a space.
pub(super) fn single(text: SharedString) -> SharedString {
    if text.contains(['\n', '\r']) {
        text.replace(['\n', '\r'], " ").into()
    } else {
        text
    }
}

struct Line {
    text: SharedString,
}

/// Style the text is laid out with, kept for its drawing: what is floating
/// (menus) is drawn without the styles of the boxes it was laid out in.
pub(crate) struct Laid {
    style: TextStyle,
    font_size: Pixels,
    line_height: Pixels,
}

impl Laid {
    fn new(window: &Window) -> Self {
        let style = window.text_style();
        Self {
            font_size: style.font_size.to_pixels(window.rem_size()),
            style,
            line_height: window.line_height(),
        }
    }

    /// Place of `text`: as wide as it is where there is room, less otherwise.
    pub(super) fn request(
        text: &SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self) {
        let laid = Self::new(window);
        let whole = laid.shaped(text.clone(), window);
        let mut style = Style::default();
        style.size.width = whole.width.ceil().into();
        style.size.height = laid.line_height.into();
        style.min_size.width = Pixels::ZERO.into();
        style.max_size.width = relative(1.).into();
        (window.request_layout(style, [], cx), laid)
    }

    /// What `line` lacks in `width`; nothing if it fits.
    pub(super) fn overflow(line: &ShapedLine, width: Pixels) -> Pixels {
        // The layout rounds widths: less than a pixel is not a lack of room.
        if line.width.floor() <= width {
            Pixels::ZERO
        } else {
            line.width - width
        }
    }

    /// Draws `line`, one of this text, from `origin`.
    pub(super) fn draw(
        &self,
        line: &ShapedLine,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Err(error) = line.paint(origin, self.line_height, window, cx) {
            tracing::warn!(%error, "line of text not drawn");
        }
    }

    pub(super) fn shaped(&self, text: SharedString, window: &Window) -> ShapedLine {
        let runs = [self.style.to_run(text.len())];
        let system = window.text_system();
        system.shape_line(text, self.font_size, &runs, None)
    }

    /// The whole text where it fits in `width`, cut otherwise.
    pub(super) fn fitted(&self, text: SharedString, width: Pixels, window: &Window) -> ShapedLine {
        let whole = self.shaped(text.clone(), window);
        if Self::overflow(&whole, width) == Pixels::ZERO {
            return whole;
        }
        let font = self.style.font();
        let mut wrapper = window.text_system().line_wrapper(font, self.font_size);
        // Shortened with the text; `shaped` makes its own.
        let mut runs = vec![self.style.to_run(text.len())];
        let cut = wrapper.truncate_line(text, width, ELLIPSIS, &mut runs);
        self.shaped(cut, window)
    }
}

impl IntoElement for Line {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Line {
    type RequestLayoutState = Laid;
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
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = laid.fitted(self.text.clone(), bounds.size.width, window);
        laid.draw(&line, bounds.origin, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_become_spaces() {
        assert_eq!(single("one\ntwo\r\nthree".into()), "one two  three");
        assert_eq!(single("Thème".into()), "Thème");
    }
}
