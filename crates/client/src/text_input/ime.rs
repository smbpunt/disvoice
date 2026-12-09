//! Saisie par le système (méthodes de saisie, accents, palette de
//! caractères) : positions en unités UTF-16, converties par `TextField`,
//! qui nettoie aussi le texte composé dans un champ à plusieurs lignes
//! comme le texte tapé.

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point};

use super::TextInput;

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.state.range_from_utf16(&range_utf16);
        actual_range.replace(self.state.range_to_utf16(&range));
        Some(self.state.text().get(range)?.to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.state.selection();
        Some(UTF16Selection {
            range: self.state.range_to_utf16(&selection),
            reversed: self.state.cursor() == selection.start && !selection.is_empty(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state
            .marked()
            .map(|range| self.state.range_to_utf16(&range))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.state.unmark();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(cx, |state| state.replace(range_utf16, new_text));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(cx, |state| {
            state.replace_and_mark(range_utf16, new_text, new_selected_range_utf16);
        });
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.state.range_from_utf16(&range_utf16);
        if self.state.is_multiline() {
            return self.range_bounds(range, window);
        }
        let layout = self.layout.as_ref()?;
        let x = |offset| layout.x_for_index(self.state.to_display(offset, self.masked));
        Some(Bounds::from_corners(
            point(bounds.left() + x(range.start), bounds.top()),
            point(bounds.left() + x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if self.state.is_multiline() {
            let offset = self.index_at_point(position, window);
            return Some(self.state.range_to_utf16(&(offset..offset)).start);
        }
        let local = self.bounds?.localize(&position)?;
        let layout = self.layout.as_ref()?;
        let display = layout.index_for_x(local.x)?;
        let offset = self.state.from_display(display, self.masked);
        Some(self.state.range_to_utf16(&(offset..offset)).start)
    }
}
