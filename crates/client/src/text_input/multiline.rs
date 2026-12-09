//! Variante à plusieurs lignes du champ (zone d'écriture, F197) : le
//! texte se replie à la largeur du champ, qui grandit jusqu'à
//! [`COMPOSER_LINES`] lignes puis défile. Flèches haut et bas, clics et
//! sélection passent par les lignes visuelles de [`Rows`].
//!
//! La mise en page gardée est celle du texte qu'elle a mis en forme : si
//! deux touches arrivent avant un dessin, la seconde remet le texte en
//! forme au lieu de lire une mise en page périmée.

use disvoice_client_core::app::COMPOSER_LINES;
use std::ops::Range;

use gpui::{
    Bounds, Context, Font, Hsla, Pixels, Point, ScrollWheelEvent, TextRun, Window, WrappedLine,
    point,
};

use disvoice_client_core::app::TextField;

use super::TextInput;
use super::rows::{Direction, Rows};

/// Flèche seule, ou avec Maj pour étendre la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Extend {
    Move,
    Select,
}

/// Police, taille et largeur du dernier dessin : de quoi remettre le texte
/// en forme entre deux dessins.
#[derive(Clone)]
pub(super) struct Shaping {
    font: Font,
    font_size: Pixels,
    pub(super) color: Hsla,
    pub(super) line_height: Pixels,
    width: Pixels,
}

/// Lignes visuelles d'un texte, et ce texte.
#[derive(Default)]
pub(super) struct Laid {
    pub(super) text: String,
    pub(super) rows: Rows,
}

/// État propre à la variante à plusieurs lignes.
#[derive(Default)]
pub(super) struct Lines {
    pub(super) shaping: Option<Shaping>,
    pub(super) laid: Option<Laid>,
    /// Origine du texte dans la fenêtre, défilement compris.
    pub(super) origin: Point<Pixels>,
    pub(super) scroll_y: Pixels,
    /// Ramener le curseur dans la zone visible au prochain dessin.
    pub(super) autoscroll: bool,
    /// Abscisse visée par les flèches haut et bas successives.
    goal_x: Option<Pixels>,
}

impl Lines {
    /// Après toute modification ou tout déplacement autre que vertical.
    pub(super) fn changed(&mut self) {
        self.goal_x = None;
        self.autoscroll = true;
    }
}

impl TextInput {
    /// Lignes visuelles du texte actuel (voir l'en-tête du module) ;
    /// `None` avant le premier dessin.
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

    /// Position du texte sous un point de la fenêtre.
    pub(super) fn index_at_point(&mut self, position: Point<Pixels>, window: &mut Window) -> usize {
        let origin = self.lines.origin;
        self.rows(window)
            .map_or(0, |rows| rows.index_at(position - origin))
    }

    /// Coins, dans la fenêtre, d'une plage du texte (méthodes de saisie).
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

    /// Flèche haut ou bas, avec Maj pour étendre la sélection ; la colonne
    /// visée est gardée d'une flèche à la suivante.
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

    /// Molette : défile le texte, borné au dessin suivant.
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

/// Où va une flèche haut ou bas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowTarget {
    /// À la liste des pseudos proposés (F113), qui la parcourt.
    List,
    /// Au curseur, qui change de ligne (F197).
    Cursor,
}

/// Flèche haut ou bas : à la liste des pseudos si elle est ouverte ou si
/// le champ tient sur une ligne, sinon au curseur.
pub(super) fn arrow_target(multiline: bool, list_open: bool) -> ArrowTarget {
    if multiline && !list_open {
        ArrowTarget::Cursor
    } else {
        ArrowTarget::List
    }
}

/// Maj+Entrée (F197) : un saut de ligne à la place de la sélection.
pub(super) fn newline(state: &mut TextField) {
    state.replace(None, "\n");
}

/// Lignes visibles pour `rows` lignes de texte : le champ grandit jusqu'à
/// [`COMPOSER_LINES`], puis défile (F197).
pub(super) fn visible_rows(rows: usize) -> usize {
    rows.clamp(1, COMPOSER_LINES)
}

/// Défilement : ramené pour que le curseur (ordonnée `caret`, s'il faut le
/// suivre) soit visible, puis borné au texte.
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

/// Police et tailles du texte à dessiner, pour la largeur `width`.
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

/// Lignes visuelles du texte écrit d'une seule couleur.
pub(super) fn plain_rows(text: &str, shaping: &Shaping, window: &Window) -> Rows {
    let run = plain_run(text, shaping, shaping.color);
    Rows::from_lines(&shape(text, &[run], shaping, window), shaping.line_height)
}

/// Lignes écrites mises en forme et repliées ; aucune si la mise en forme
/// échoue (le champ reste alors utilisable, sans dessin du texte).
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
            tracing::warn!("mise en forme de la zone d'écriture : {error}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// F113, F197 : les flèches vont à la liste des pseudos quand elle est
    /// ouverte, et toujours dans un champ sur une ligne ; sinon au curseur.
    #[test]
    fn arrows_go_to_the_list_when_it_is_open() {
        assert_eq!(arrow_target(true, false), ArrowTarget::Cursor);
        assert_eq!(arrow_target(true, true), ArrowTarget::List);
        assert_eq!(arrow_target(false, false), ArrowTarget::List);
        assert_eq!(arrow_target(false, true), ArrowTarget::List);
    }

    /// F197 : Maj+Entrée insère un saut de ligne au curseur, ou à la place
    /// de la sélection.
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

    /// F197 : une ligne au moins, huit au plus.
    #[test]
    fn the_field_grows_up_to_eight_lines() {
        assert_eq!(visible_rows(0), 1);
        assert_eq!(visible_rows(3), 3);
        assert_eq!(visible_rows(8), 8);
        assert_eq!(visible_rows(40), 8);
    }

    /// F197 : au-delà de huit lignes, le texte défile pour garder le
    /// curseur visible, borné au texte.
    #[test]
    fn scrolling_follows_the_cursor() {
        let (line, visible, content) = (px(20.), px(160.), px(800.));
        // Curseur sur la dixième ligne : défilé de deux lignes.
        assert_eq!(
            scrolled(Pixels::ZERO, Some(px(180.)), content, visible, line),
            px(40.)
        );
        // Curseur remonté au-dessus : défilé jusqu'à lui.
        assert_eq!(
            scrolled(px(300.), Some(px(100.)), content, visible, line),
            px(100.)
        );
        // Sans curseur à suivre (molette) : borné au texte.
        assert_eq!(scrolled(px(900.), None, content, visible, line), px(640.));
        assert_eq!(
            scrolled(px(50.), None, px(100.), visible, line),
            Pixels::ZERO
        );
    }
}
