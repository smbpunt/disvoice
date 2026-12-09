//! Champ de saisie, sur une ligne ou sur plusieurs (zone d'écriture,
//! F197). L'édition (curseur, sélection, composition, limite de longueur,
//! nettoyage d'un collage) est celle de `TextField`, dans `client-core` ;
//! ce widget traduit touches et clics, dessine le résultat et signale
//! chaque changement à la vue racine.

mod element;
mod ime;
mod lines_element;
mod multiline;
mod rows;

use std::ops::Range;

use disvoice_client_core::app::{Field, FieldView, FormatButton, TextField};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, Render, ShapedLine, SharedString, Styled as _,
    Window, div,
};

use crate::keys::{
    Backspace, Copy, Cut, Delete, Down, End, FocusNext, FocusPrevious, FormatBold, FormatItalic,
    Home, Left, MULTILINE_INPUT, Newline, Paste, Right, SelectAll, SelectDown, SelectLeft,
    SelectRight, SelectUp, Submit, TEXT_INPUT, Up,
};
use crate::{keys, theme};
use element::TextElement;
use lines_element::LinesElement;
use multiline::{ArrowTarget, Extend, Lines, arrow_target, newline};
use rows::Direction;

/// Ce que le champ signale à la vue racine.
pub(crate) enum InputEvent {
    /// Le texte a changé.
    Changed(String),
    /// Entrée.
    Submit,
    /// Tab : le modèle choisit le champ suivant.
    FocusNext,
    /// Maj+Tab : le modèle choisit le champ précédent.
    FocusPrevious,
    /// Flèche haut : le modèle parcourt la liste proposée, s'il y en a une.
    ArrowUp,
    /// Flèche bas : idem, dans l'autre sens.
    ArrowDown,
    /// Le curseur a bougé : sa place, en octets.
    Caret(usize),
    /// Bouton de la barre d'outils ou raccourci (F195, F196), avec la
    /// sélection à ce moment, en octets : le modèle calcule l'effet.
    Format(FormatButton, Range<usize>),
}

/// Champ de saisie.
pub(crate) struct TextInput {
    field: Field,
    state: TextField,
    masked: bool,
    placeholder: SharedString,
    focus: FocusHandle,
    /// Dernière révision du modèle reprise dans le champ.
    applied: u64,
    /// Ligne dessinée et sa place, pour les clics et la saisie (champ sur
    /// une ligne).
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// Mise en page et défilement de la variante à plusieurs lignes.
    lines: Lines,
    /// Liste des pseudos proposés ouverte (F113) : les flèches haut et bas
    /// lui reviennent au lieu de déplacer le curseur.
    list_open: bool,
    selecting: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    /// Champ vide, avec la limite, le masquage et les lignes propres au
    /// champ.
    pub(crate) fn new(field: Field, cx: &mut Context<Self>) -> Self {
        let state = if field.multiline() {
            TextField::multiline(field.max_chars())
        } else {
            TextField::new(field.max_chars())
        };
        Self {
            field,
            state,
            masked: field.masked(),
            placeholder: SharedString::default(),
            focus: cx.focus_handle(),
            applied: 0,
            layout: None,
            bounds: None,
            lines: Lines::default(),
            list_open: false,
            selecting: false,
        }
    }

    /// Champ édité.
    pub(crate) fn field(&self) -> Field {
        self.field
    }

    /// Reprend le texte du modèle s'il l'a réécrit depuis, curseur (et
    /// sélection, après un bouton de mise en forme) à la place qu'il
    /// demande.
    pub(crate) fn sync(&mut self, view: &FieldView, cx: &mut Context<Self>) {
        if view.revision > self.applied {
            self.applied = view.revision;
            self.state.set_text(&view.text);
            match (view.anchor, view.cursor) {
                (Some(anchor), Some(cursor)) => {
                    self.state.move_to(anchor);
                    self.state.select_to(cursor);
                }
                (None, Some(cursor)) => self.state.move_to(cursor),
                (_, None) => {}
            }
            self.lines.changed();
            cx.notify();
        }
    }

    /// Texte d'invite affiché quand le champ est vide.
    pub(crate) fn set_placeholder(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.placeholder != text {
            self.placeholder = SharedString::from(text.to_owned());
            cx.notify();
        }
    }

    /// Signale si la liste des pseudos proposés est ouverte (F113) : les
    /// flèches haut et bas vont alors à elle.
    pub(crate) fn set_list_open(&mut self, open: bool) {
        self.list_open = open;
    }

    /// Bouton de la barre d'outils ou raccourci : transmis avec la
    /// sélection (F195, F196).
    pub(crate) fn format(&mut self, button: FormatButton, cx: &mut Context<Self>) {
        cx.emit(InputEvent::Format(button, self.state.selection()));
    }

    /// Modifie l'état et signale le nouveau texte s'il a changé, puis la
    /// place du curseur si elle a changé ou si le texte a changé.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut TextField)) {
        let before = self.state.text().to_owned();
        let cursor = self.state.cursor();
        edit(&mut self.state);
        self.lines.changed();
        let changed = self.state.text() != before;
        if changed {
            cx.emit(InputEvent::Changed(self.state.text().to_owned()));
        }
        if changed || self.state.cursor() != cursor {
            cx.emit(InputEvent::Caret(self.state.cursor()));
        }
        cx.notify();
    }

    /// Flèche haut ou bas, à la liste des pseudos ou au curseur
    /// ([`arrow_target`]).
    fn arrow(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        match arrow_target(self.state.is_multiline(), self.list_open) {
            ArrowTarget::Cursor => self.vertical(direction, Extend::Move, window, cx),
            ArrowTarget::List => cx.emit(match direction {
                Direction::Up => InputEvent::ArrowUp,
                Direction::Down => InputEvent::ArrowDown,
            }),
        }
    }

    /// Raccourci de mise en forme (F196) : le bouton qu'il donne.
    fn shortcut(&mut self, action: &dyn gpui::Action, cx: &mut Context<Self>) {
        if let Some(button) = keys::format_button(action) {
            self.format(button, cx);
        }
    }

    fn index_for_mouse(&mut self, position: Point<Pixels>, window: &mut Window) -> usize {
        if self.state.is_multiline() {
            return self.index_at_point(position, window);
        }
        let (Some(bounds), Some(line)) = (self.bounds.as_ref(), self.layout.as_ref()) else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.state.text().len();
        }
        let display = line.closest_index_for_x(position.x - bounds.left());
        self.state.from_display(display, self.masked)
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        self.selecting = true;
        let index = self.index_for_mouse(event.position, window);
        self.change(cx, |state| {
            if event.modifiers.shift {
                state.select_to(index);
            } else {
                state.move_to(index);
            }
        });
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            let index = self.index_for_mouse(event.position, window);
            self.change(cx, |state| state.select_to(index));
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.change(cx, |state| state.replace(None, &text));
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.masked && !self.state.selection().is_empty() {
            let text = self.state.selected_text().to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, window, cx);
        if !self.masked {
            self.change(cx, |state| state.replace(None, ""));
        }
    }

    fn render_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let frame = div()
            .w_full()
            .px(t.space.xl)
            .py(t.space.md)
            .rounded(t.radius.lg)
            .border(t.size.border)
            .border_color(t.color.border_strong)
            .bg(t.color.field)
            .text_color(t.color.text)
            .line_height(t.size.line);
        if self.state.is_multiline() {
            frame.child(LinesElement::new(cx.entity()))
        } else {
            frame.child(TextElement::new(cx.entity()))
        }
    }

    /// Touches propres à la variante à plusieurs lignes (F196, F197).
    fn multiline_actions(&self, base: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        base.on_action(cx.listener(|this, _: &Newline, _, cx| {
            this.change(cx, newline);
        }))
        .on_action(cx.listener(|this, _: &SelectUp, window, cx| {
            this.vertical(Direction::Up, Extend::Select, window, cx);
        }))
        .on_action(cx.listener(|this, _: &SelectDown, window, cx| {
            this.vertical(Direction::Down, Extend::Select, window, cx);
        }))
        .on_action(cx.listener(|this, action: &FormatBold, _, cx| {
            this.shortcut(action, cx);
        }))
        .on_action(cx.listener(|this, action: &FormatItalic, _, cx| {
            this.shortcut(action, cx);
        }))
        .on_scroll_wheel(cx.listener(Self::scroll))
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div().w_full();
        let base = if self.state.is_multiline() {
            self.multiline_actions(base.key_context(MULTILINE_INPUT), cx)
        } else {
            base.key_context(TEXT_INPUT)
        };
        base.track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(
                cx.listener(|this, _: &Backspace, _, cx| this.change(cx, TextField::backspace)),
            )
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.change(cx, TextField::delete)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.change(cx, TextField::move_left)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.change(cx, TextField::move_right)))
            .on_action(
                cx.listener(|this, _: &SelectLeft, _, cx| this.change(cx, TextField::select_left)),
            )
            .on_action(
                cx.listener(|this, _: &SelectRight, _, cx| {
                    this.change(cx, TextField::select_right)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectAll, _, cx| this.change(cx, TextField::select_all)),
            )
            .on_action(cx.listener(|this, _: &Home, _, cx| this.change(cx, TextField::home)))
            .on_action(cx.listener(|this, _: &End, _, cx| this.change(cx, TextField::end)))
            .on_action(cx.listener(|_, _: &Submit, _, cx| cx.emit(InputEvent::Submit)))
            .on_action(cx.listener(|_, _: &FocusNext, _, cx| cx.emit(InputEvent::FocusNext)))
            .on_action(
                cx.listener(|_, _: &FocusPrevious, _, cx| cx.emit(InputEvent::FocusPrevious)),
            )
            .on_action(
                cx.listener(|this, _: &Up, window, cx| this.arrow(Direction::Up, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Down, window, cx| this.arrow(Direction::Down, window, cx)),
            )
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .child(self.render_line(cx))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
