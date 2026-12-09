//! Saisie à plusieurs lignes bâtie sur `TextField` de `client-core`, sans
//! le modifier : `TextField` remplace tout `\n` par une espace (champ sur
//! une ligne), donc le brouillon y garde ses sauts de ligne sous la forme
//! U+2028 (séparateur de ligne), qu'il ne touche pas. Le dessin les
//! remplace par `\n` ; une position du contenu et une position du texte
//! dessiné diffèrent de 2 octets par saut (U+2028 fait 3 octets, `\n` 1),
//! et pas du tout en unités UTF-16 (1 chacun), ce qui garde les méthodes de
//! saisie du système exactes.
//!
//! Lignes repliées : `shape_text` de GPUI rend une `WrappedLine` par ligne
//! écrite ; les lignes visuelles sont lues dans ses `wrap_boundaries`.
//! Hauteur : 8 lignes visibles au plus, puis défilement (F197).

use std::ops::Range;
use std::sync::Arc;

use disvoice_client_core::app::TextField;
use gpui::{
    App, Bounds, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, ScrollWheelEvent, Style, Styled as _, TextAlign,
    TextRun, UTF16Selection, Window, WrappedLine, div, fill, point, px, relative, size,
};

use crate::Palette;

/// Mise en page d'une ligne écrite (repliée ou non).
pub type Layout = Arc<gpui::WrappedLineLayout>;

/// Séparateur de ligne gardé dans `TextField`.
pub const LS: char = '\u{2028}';
/// Lignes visibles au plus.
pub const MAX_LINES: usize = 8;

/// Une ligne visuelle : plage dans le texte dessiné, rang de la ligne
/// écrite, abscisse de son début dans la ligne non repliée, ordonnée.
#[derive(Clone, Debug)]
pub struct Visual {
    pub range: Range<usize>,
    pub para: usize,
    pub start_x: Pixels,
    pub y: Pixels,
    /// Dernière ligne visuelle de sa ligne écrite.
    pub last: bool,
}

/// Lignes visuelles de lignes écrites mises en forme (une `WrappedLine`
/// chacune, séparées par un `\n` dans le texte dessiné).
pub fn visual_lines(lines: &[Layout], line_height: Pixels) -> Vec<Visual> {
    let mut out = Vec::new();
    let mut base = 0;
    let mut y = px(0.);
    for (para, line) in lines.iter().enumerate() {
        let unwrapped = &line.unwrapped_layout;
        let mut start = 0;
        let mut start_x = px(0.);
        for boundary in line.wrap_boundaries.iter() {
            let glyph = &unwrapped.runs[boundary.run_ix].glyphs[boundary.glyph_ix];
            out.push(Visual {
                range: base + start..base + glyph.index,
                para,
                start_x,
                y,
                last: false,
            });
            y += line_height;
            start = glyph.index;
            start_x = glyph.position.x;
        }
        out.push(Visual {
            range: base + start..base + line.len(),
            para,
            start_x,
            y,
            last: true,
        });
        y += line_height;
        base += line.len() + 1;
    }
    out
}

/// Ligne visuelle d'une position du texte dessiné. Une position de repli
/// appartient à la ligne qui commence par elle (GPUI, dans
/// `position_for_index`, la place à la fin de la ligne précédente).
pub fn visual_of(visuals: &[Visual], index: usize) -> usize {
    visuals
        .iter()
        .position(|v| v.range.contains(&index) || (v.last && v.range.end == index))
        .unwrap_or(visuals.len().saturating_sub(1))
}

/// Début de ligne écrite (octet) de chaque `WrappedLine`.
fn para_starts(lines: &[Layout]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(lines.len());
    let mut base = 0;
    for line in lines {
        starts.push(base);
        base += line.len() + 1;
    }
    starts
}

/// Position (coin haut gauche du caractère) d'un indice du texte dessiné.
pub fn position_of(lines: &[Layout], visuals: &[Visual], index: usize) -> Point<Pixels> {
    let v = &visuals[visual_of(visuals, index)];
    let base = para_starts(lines)[v.para];
    let x = lines[v.para].unwrapped_layout.x_for_index(index - base) - v.start_x;
    point(x, v.y)
}

/// `LineLayout::closest_index_for_x` de GPUI 0.2.2 rend la fin de la ligne
/// pour tout point du dernier glyphe (il ne compare jamais au bord droit) :
/// on corrige en comparant au milieu du dernier caractère.
fn closest(layout: &gpui::LineLayout, x: Pixels) -> usize {
    let index = layout.closest_index_for_x(x);
    if index != layout.len || layout.len == 0 {
        return index;
    }
    let last = layout
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .map(|g| (g.index, g.position.x))
        .next_back();
    match last {
        Some((ix, gx)) if x < gx + (layout.width - gx) / 2. => ix,
        _ => index,
    }
}

/// Indice du texte dessiné le plus proche d'un point (repère du texte).
pub fn index_at(
    lines: &[Layout],
    visuals: &[Visual],
    line_height: Pixels,
    at: Point<Pixels>,
) -> usize {
    if visuals.is_empty() {
        return 0;
    }
    let row = (f32::from(at.y) / f32::from(line_height)).floor().max(0.) as usize;
    let v = &visuals[row.min(visuals.len() - 1)];
    let base = para_starts(lines)[v.para];
    let local = closest(&lines[v.para].unwrapped_layout, at.x + v.start_x) + base;
    // Au-delà de la fin d'une ligne repliée : avant son dernier caractère
    // (l'espace où GPUI a replié), pour rester sur la même ligne visuelle.
    let end = if v.last {
        v.range.end
    } else {
        v.range.end.saturating_sub(1).max(v.range.start)
    };
    local.clamp(v.range.start, end)
}

/// Saisie à plusieurs lignes.
pub struct Composer {
    pub field: TextField,
    pub focus: FocusHandle,
    pub palette: Palette,
    pub font_family: gpui::SharedString,
    /// Dernière mise en page : lignes écrites, lignes visuelles, origine du
    /// texte (défilement compris), place de l'élément, hauteur de ligne.
    pub lines: Vec<Layout>,
    pub visuals: Vec<Visual>,
    pub origin: Point<Pixels>,
    pub bounds: Option<Bounds<Pixels>>,
    pub line_height: Pixels,
    pub scroll_y: Pixels,
    /// Ramener le curseur dans la zone visible au prochain dessin.
    pub autoscroll: bool,
    /// Abscisse visée par les flèches haut et bas.
    goal_x: Option<Pixels>,
    selecting: bool,
}

impl Composer {
    pub fn new(palette: Palette, font_family: gpui::SharedString, cx: &mut Context<Self>) -> Self {
        Self {
            field: TextField::new(Some(2000)),
            focus: cx.focus_handle(),
            palette,
            font_family,
            lines: Vec::new(),
            visuals: Vec::new(),
            origin: point(px(0.), px(0.)),
            bounds: None,
            line_height: px(20.),
            scroll_y: px(0.),
            autoscroll: true,
            goal_x: None,
            selecting: false,
        }
    }

    /// Remplace le brouillon (lignes écrites).
    pub fn set_lines(&mut self, lines: &[String]) {
        let text = lines.join(&LS.to_string());
        self.field.set_text(&text);
        self.autoscroll = true;
    }

    pub fn display_text(&self) -> String {
        self.field.text().replace(LS, "\n")
    }

    /// Position du contenu → position du texte dessiné.
    pub fn to_display(&self, offset: usize) -> usize {
        let text = self.field.text();
        let offset = offset.min(text.len());
        offset - 2 * text[..offset].matches(LS).count()
    }

    /// Position du texte dessiné → position du contenu.
    pub fn content_offset(&self, display: usize) -> usize {
        let mut d = 0;
        for (i, ch) in self.field.text().char_indices() {
            if d >= display {
                return i;
            }
            d += if ch == LS { 1 } else { ch.len_utf8() };
        }
        self.field.text().len()
    }

    /// Indice du contenu sous un point de la fenêtre.
    pub fn index_for_point(&self, at: Point<Pixels>) -> usize {
        let local = at - self.origin;
        let display = index_at(&self.lines, &self.visuals, self.line_height, local);
        self.content_offset(display)
    }

    /// Point de la fenêtre du coin haut gauche du caractère `offset`.
    pub fn point_for_index(&self, offset: usize) -> Point<Pixels> {
        self.origin + position_of(&self.lines, &self.visuals, self.to_display(offset))
    }

    /// Flèche haut (`-1`) ou bas (`+1`), avec ou sans sélection.
    pub fn vertical(&mut self, dir: i32, select: bool) {
        if self.visuals.is_empty() {
            return;
        }
        let cursor = self.to_display(self.field.cursor());
        let row = visual_of(&self.visuals, cursor);
        let pos = position_of(&self.lines, &self.visuals, cursor);
        let goal = *self.goal_x.get_or_insert(pos.x);
        let target_row = row as i32 + dir;
        let target = if target_row < 0 {
            0
        } else if target_row as usize >= self.visuals.len() {
            self.display_text().len()
        } else {
            let y = self.visuals[target_row as usize].y + self.line_height / 2.;
            index_at(&self.lines, &self.visuals, self.line_height, point(goal, y))
        };
        let offset = self.content_offset(target);
        if select {
            self.field.select_to(offset);
        } else {
            self.field.move_to(offset);
        }
        self.goal_x = Some(goal);
        self.autoscroll = true;
    }

    /// Modification ordinaire : l'abscisse visée est oubliée.
    pub fn edit(&mut self, f: impl FnOnce(&mut TextField)) {
        f(&mut self.field);
        self.goal_x = None;
        self.autoscroll = true;
    }

    /// Bouton enfoncé : place le curseur (ou étend la sélection avec Maj).
    /// Appelé par l'élément, et par les clics programmés de `measure`.
    pub fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        self.selecting = true;
        let index = self.index_for_point(ev.position);
        self.edit(|f| {
            if ev.modifiers.shift {
                f.select_to(index)
            } else {
                f.move_to(index)
            }
        });
        self.autoscroll = false;
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && ev.pressed_button == Some(MouseButton::Left) {
            let index = self.index_for_point(ev.position);
            self.field.select_to(index);
            cx.notify();
        }
    }

    fn scroll(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = ev.delta.pixel_delta(self.line_height).y;
        self.scroll_y = (self.scroll_y - delta).max(px(0.));
        cx.notify();
    }
}

impl Focusable for Composer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &self.palette;
        div()
            .id("composer")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll_wheel(cx.listener(Self::scroll))
            .mx(px(24.))
            .mb(px(16.))
            // Largeur bornée : des lignes du brouillon se replient.
            .max_w(px(420.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(p.border)
            .bg(p.field)
            .text_color(p.text)
            .font_family(self.font_family.clone())
            .child(ComposerElement { input: cx.entity() })
    }
}

/// Élément de dessin du texte, de la sélection et du curseur.
struct ComposerElement {
    input: Entity<Composer>,
}

impl IntoElement for ComposerElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

fn runs_for(text: &str, window: &Window) -> Vec<TextRun> {
    let style = window.text_style();
    vec![TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }]
}

fn shape(text: &str, width: Pixels, window: &mut Window) -> Vec<WrappedLine> {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let runs = runs_for(text, window);
    window
        .text_system()
        .shape_text(text.to_string().into(), font_size, &runs, Some(width), None)
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

impl Element for ComposerElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        let text = self.input.read(cx).display_text();
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let id = window.request_measured_layout(style, move |_, available, window, _| {
            let width = match available.width {
                gpui::AvailableSpace::Definite(w) => w,
                _ => px(600.),
            };
            let lines = shape(&text, width, window);
            let rows: usize = lines.iter().map(|l| l.wrap_boundaries.len() + 1).sum();
            size(width, line_height * rows.clamp(1, MAX_LINES) as f32)
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let line_height = window.line_height();
        let text = self.input.read(cx).display_text();
        let wrapped = shape(&text, bounds.size.width, window);
        let lines: Vec<Layout> = wrapped.iter().map(|l| Arc::clone(&**l)).collect();
        let visuals = visual_lines(&lines, line_height);
        let (focus, selection, cursor, mut scroll_y, autoscroll, palette) = {
            let c = self.input.read(cx);
            let sel = c.field.selection();
            (
                c.focus.clone(),
                c.to_display(sel.start)..c.to_display(sel.end),
                c.to_display(c.field.cursor()),
                c.scroll_y,
                c.autoscroll,
                c.palette.clone(),
            )
        };
        let content_h = line_height * visuals.len().max(1) as f32;
        let caret = position_of(&lines, &visuals, cursor);
        if autoscroll {
            if caret.y < scroll_y {
                scroll_y = caret.y;
            } else if caret.y + line_height > scroll_y + bounds.size.height {
                scroll_y = caret.y + line_height - bounds.size.height;
            }
        }
        scroll_y = scroll_y.clamp(px(0.), (content_h - bounds.size.height).max(px(0.)));
        let origin = point(bounds.left(), bounds.top() - scroll_y);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if !selection.is_empty() {
                // Un rectangle par ligne visuelle touchée.
                let first = visual_of(&visuals, selection.start);
                let last = visual_of(&visuals, selection.end);
                for row in first..=last {
                    let v = &visuals[row];
                    let a = if row == first {
                        position_of(&lines, &visuals, selection.start).x
                    } else {
                        px(0.)
                    };
                    let b = if row == last {
                        position_of(&lines, &visuals, selection.end).x
                    } else {
                        position_of(&lines, &visuals, v.range.end.max(v.range.start)).x + px(4.)
                    };
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin.x + a, origin.y + v.y),
                            point(origin.x + b, origin.y + v.y + line_height),
                        ),
                        palette.selection,
                    ));
                }
            }
            let mut y = origin.y;
            for line in &wrapped {
                let _ = line.paint(
                    point(origin.x, y),
                    line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                y += line.size(line_height).height;
            }
            if focus.is_focused(window) && selection.is_empty() {
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x + caret.x, origin.y + caret.y),
                        size(px(1.5), line_height),
                    ),
                    palette.text,
                ));
            }
        });
        self.input.update(cx, |c, _| {
            c.lines = lines;
            c.visuals = visuals;
            c.origin = origin;
            c.bounds = Some(bounds);
            c.line_height = line_height;
            c.scroll_y = scroll_y;
            c.autoscroll = false;
        });
    }
}

impl EntityInputHandler for Composer {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.field.range_from_utf16(&range_utf16);
        actual.replace(self.field.range_to_utf16(&range));
        Some(self.field.text().get(range)?.replace(LS, "\n"))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.field.selection();
        Some(UTF16Selection {
            range: self.field.range_to_utf16(&sel),
            reversed: self.field.cursor() == sel.start && !sel.is_empty(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.field.marked().map(|r| self.field.range_to_utf16(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.field.unmark();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text
            .replace("\r\n", "\n")
            .replace(['\r', '\n'], &LS.to_string());
        self.edit(|f| f.replace(range, &text));
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit(|f| f.replace_and_mark(range, text, selected));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.field.range_from_utf16(&range_utf16);
        let a = self.point_for_index(range.start);
        let b = self.point_for_index(range.end);
        Some(Bounds::from_corners(
            a,
            point(b.x.max(a.x), b.y + self.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.index_for_point(at);
        Some(self.field.range_to_utf16(&(offset..offset)).start)
    }
}
