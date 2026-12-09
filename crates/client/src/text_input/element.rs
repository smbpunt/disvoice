//! Dessin du champ : texte (ou invite), sélection, composition soulignée et
//! curseur.

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, PaintQuad, Pixels, ShapedLine, Style, TextRun,
    UnderlineStyle, Window, fill, point, relative, size,
};

use super::TextInput;
use crate::theme::{self, Theme};

/// Élément dessinant un [`TextInput`].
pub(super) struct TextElement {
    input: Entity<TextInput>,
}

impl TextElement {
    pub(super) fn new(input: Entity<TextInput>) -> Self {
        Self { input }
    }
}

/// Ce que la mise en page prépare pour le dessin.
pub(super) struct Prepared {
    line: ShapedLine,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl IntoElement for TextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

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
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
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
    ) -> Self::PrepaintState {
        let t = theme::current(cx);
        let input = self.input.read(cx);
        let line = shape(input, &t, window);
        let state = &input.state;
        let x = |offset| line.x_for_index(state.to_display(offset, input.masked));
        let selection = state.selection();
        let (selection, cursor) = if selection.is_empty() {
            let cursor = Bounds::new(
                point(bounds.left() + x(state.cursor()), bounds.top()),
                size(t.size.caret, bounds.size.height),
            );
            (None, Some(fill(cursor, t.color.text)))
        } else {
            let area = Bounds::from_corners(
                point(bounds.left() + x(selection.start), bounds.top()),
                point(bounds.left() + x(selection.end), bounds.bottom()),
            );
            (Some(fill(area, t.color.selection)), None)
        };
        Prepared {
            line,
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepared: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepared.selection.take() {
            window.paint_quad(selection);
        }
        let line_height = window.line_height();
        if let Err(error) = prepared.line.paint(bounds.origin, line_height, window, cx) {
            tracing::warn!("dessin d'un champ de saisie : {error}");
        }
        if focus.is_focused(window)
            && let Some(cursor) = prepared.cursor.take()
        {
            window.paint_quad(cursor);
        }
        let line = prepared.line.clone();
        self.input.update(cx, |input, _| {
            input.layout = Some(line);
            input.bounds = Some(bounds);
        });
    }
}

/// Met en forme le texte affiché, ou l'invite si le champ est vide.
fn shape(input: &TextInput, t: &Theme, window: &mut Window) -> ShapedLine {
    let style = window.text_style();
    let state = &input.state;
    let (text, color): (String, Hsla) = if state.text().is_empty() {
        (input.placeholder.to_string(), t.color.placeholder)
    } else {
        (state.display_text(input.masked), style.color)
    };
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = match state.marked().filter(|_| !state.text().is_empty()) {
        Some(marked) => {
            let start = state.to_display(marked.start, input.masked);
            let end = state.to_display(marked.end, input.masked);
            let underline = UnderlineStyle {
                color: Some(color),
                thickness: t.size.border,
                wavy: false,
            };
            marked_runs(run, start..end, underline)
        }
        None => vec![run],
    };
    let font_size = style.font_size.to_pixels(window.rem_size());
    window
        .text_system()
        .shape_line(text.into(), font_size, &runs, None)
}

/// Découpe `run` en trois : avant, pendant (souligné) et après la
/// composition en cours ; les morceaux vides sont retirés.
pub(super) fn marked_runs(
    run: TextRun,
    marked: Range<usize>,
    underline: UnderlineStyle,
) -> Vec<TextRun> {
    let total = run.len;
    [
        TextRun {
            len: marked.start,
            ..run.clone()
        },
        TextRun {
            len: marked.end - marked.start,
            underline: Some(underline),
            ..run.clone()
        },
        TextRun {
            len: total - marked.end,
            ..run
        },
    ]
    .into_iter()
    .filter(|run| run.len > 0)
    .collect()
}
