//! Élément de dessin de la zone d'écriture à plusieurs lignes (F197) :
//! hauteur mesurée sur le texte replié, puis texte, sélection, curseur et
//! défilement. L'état gardé entre deux dessins est dans [`Lines`].
//!
//! [`Lines`]: super::multiline::Lines

use gpui::{
    App, AvailableSpace, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Point, Style, TextAlign,
    UnderlineStyle, Window, WrappedLine, fill, point, relative, size,
};

use super::TextInput;
use super::element::marked_runs;
use super::multiline::{
    Laid, Shaping, plain_rows, plain_run, scrolled, shape, shaping, visible_rows,
};
use super::rows::Rows;
use crate::theme::{self, Theme};

/// Élément de dessin de la variante à plusieurs lignes.
pub(super) struct LinesElement {
    input: Entity<TextInput>,
}

impl LinesElement {
    pub(super) fn new(input: Entity<TextInput>) -> Self {
        Self { input }
    }
}

impl IntoElement for LinesElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// Ce que la mise en place prépare pour le dessin.
pub(super) struct Prepared {
    origin: Point<Pixels>,
    scroll_y: Pixels,
    caret: Point<Pixels>,
    shaping: Shaping,
    /// Lignes dessinées : le texte, ou l'invite.
    shown: Vec<WrappedLine>,
    laid: Laid,
}

impl Element for LinesElement {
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
    ) -> (LayoutId, ()) {
        let text = self.input.read(cx).state.text().to_owned();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent | AvailableSpace::MaxContent => Pixels::MAX,
            });
            let shaping = shaping(window, width);
            let rows = plain_rows(&text, &shaping, window).count();
            size(width, shaping.line_height * visible_rows(rows) as f32)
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
        cx: &mut App,
    ) -> Prepared {
        let t = theme::current(cx);
        let shaping = shaping(window, bounds.size.width);
        let line_height = shaping.line_height;
        let input = self.input.read(cx);
        let text = input.state.text().to_owned();
        let shown = shown_lines(input, &shaping, &t, window);
        // Les lignes de l'invite ne sont pas celles du texte vide.
        let rows = if text.is_empty() {
            plain_rows(&text, &shaping, window)
        } else {
            Rows::from_lines(&shown, line_height)
        };
        let caret = rows.position(input.state.cursor());
        let scroll_y = scrolled(
            input.lines.scroll_y,
            input.lines.autoscroll.then_some(caret.y),
            line_height * rows.count() as f32,
            bounds.size.height,
            line_height,
        );
        Prepared {
            origin: point(bounds.left(), bounds.top() - scroll_y),
            scroll_y,
            caret,
            shaping,
            shown,
            laid: Laid { text, rows },
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.paint_content(prepared, focus.is_focused(window), window, cx);
        });
        let laid = std::mem::take(&mut prepared.laid);
        let shaping = prepared.shaping.clone();
        let (origin, scroll_y) = (prepared.origin, prepared.scroll_y);
        self.input.update(cx, |input, _| {
            input.lines.shaping = Some(shaping);
            input.lines.laid = Some(laid);
            input.lines.origin = origin;
            input.lines.scroll_y = scroll_y;
            input.lines.autoscroll = false;
            input.bounds = Some(bounds);
        });
    }
}

impl LinesElement {
    /// Sélection, texte, puis curseur s'il n'y a pas de sélection.
    fn paint_content(&self, prepared: &Prepared, focused: bool, window: &mut Window, cx: &mut App) {
        let t = theme::current(cx);
        let selection = self.input.read(cx).state.selection();
        let (origin, line_height) = (prepared.origin, prepared.shaping.line_height);
        let rows = &prepared.laid.rows;
        for quad in selection_quads(rows, selection.clone(), origin, t.space.xs) {
            window.paint_quad(fill(quad, t.color.selection));
        }
        let mut y = origin.y;
        for line in &prepared.shown {
            let at = point(origin.x, y);
            if let Err(error) = line.paint(at, line_height, TextAlign::Left, None, window, cx) {
                tracing::warn!("dessin de la zone d'écriture : {error}");
            }
            y += line.size(line_height).height;
        }
        if focused && selection.is_empty() {
            let caret = Bounds::new(origin + prepared.caret, size(t.size.caret, line_height));
            window.paint_quad(fill(caret, t.color.text));
        }
    }
}

/// Lignes à dessiner : le texte, composition en cours soulignée, ou
/// l'invite quand il est vide.
fn shown_lines(
    input: &TextInput,
    shaping: &Shaping,
    t: &Theme,
    window: &Window,
) -> Vec<WrappedLine> {
    let text = input.state.text();
    if text.is_empty() {
        let placeholder = input.placeholder.to_string();
        let run = plain_run(&placeholder, shaping, t.color.placeholder);
        return shape(&placeholder, &[run], shaping, window);
    }
    let run = plain_run(text, shaping, shaping.color);
    let underline = UnderlineStyle {
        color: Some(shaping.color),
        thickness: t.size.border,
        wavy: false,
    };
    let runs = match input.state.marked() {
        Some(marked) => marked_runs(run, marked, underline),
        None => vec![run],
    };
    shape(text, &runs, shaping, window)
}

/// Un rectangle par ligne visuelle touchée par la sélection ; une ligne
/// entièrement prise déborde de `newline` pour montrer son saut de ligne.
fn selection_quads(
    rows: &Rows,
    selection: std::ops::Range<usize>,
    origin: Point<Pixels>,
    newline: Pixels,
) -> Vec<Bounds<Pixels>> {
    if selection.is_empty() || rows.is_empty() {
        return Vec::new();
    }
    let (first, last) = (rows.row_of(selection.start), rows.row_of(selection.end));
    let (start, end) = (rows.position(selection.start), rows.position(selection.end));
    let line_height = rows.line_height();
    (first..=last)
        .filter_map(|at| {
            let row = rows.row(at)?;
            let left = if at == first { start.x } else { Pixels::ZERO };
            let right = if at == last {
                end.x
            } else {
                row.end_x() + newline
            };
            let top = line_height * at as f32;
            Some(Bounds::from_corners(
                origin + point(left, top),
                origin + point(right, top + line_height),
            ))
        })
        .collect()
}
