//! Champ de saisie sur une ligne. L'édition (curseur, sélection,
//! composition, limite de longueur) est celle de `TextField`, dans
//! `client-core` ; ce widget traduit touches et clics, dessine le résultat
//! et signale chaque changement à la vue racine.

mod element;
mod ime;

use disvoice_client_core::app::{Field, FieldView, TextField};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, Render, ShapedLine, SharedString, Styled as _,
    Window, div,
};

use crate::keys::{
    Backspace, Copy, Cut, Delete, Down, End, FocusNext, FocusPrevious, Home, Left, Paste, Right,
    SelectAll, SelectLeft, SelectRight, Submit, TEXT_INPUT, Up,
};
use crate::theme;
use element::TextElement;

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
    /// Ligne dessinée et sa place, pour les clics et la saisie.
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    selecting: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    /// Champ vide, avec la limite et le masquage propres au champ.
    pub(crate) fn new(field: Field, cx: &mut Context<Self>) -> Self {
        Self {
            field,
            state: TextField::new(field.max_chars()),
            masked: field.masked(),
            placeholder: SharedString::default(),
            focus: cx.focus_handle(),
            applied: 0,
            layout: None,
            bounds: None,
            selecting: false,
        }
    }

    /// Champ édité.
    pub(crate) fn field(&self) -> Field {
        self.field
    }

    /// Reprend le texte du modèle s'il l'a réécrit depuis, curseur à la
    /// place qu'il demande.
    pub(crate) fn sync(&mut self, view: &FieldView, cx: &mut Context<Self>) {
        if view.revision > self.applied {
            self.applied = view.revision;
            self.state.set_text(&view.text);
            if let Some(cursor) = view.cursor {
                self.state.move_to(cursor);
            }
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

    /// Modifie l'état et signale le nouveau texte s'il a changé, puis la
    /// place du curseur si elle a changé ou si le texte a changé.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut TextField)) {
        let before = self.state.text().to_owned();
        let cursor = self.state.cursor();
        edit(&mut self.state);
        let changed = self.state.text() != before;
        if changed {
            cx.emit(InputEvent::Changed(self.state.text().to_owned()));
        }
        if changed || self.state.cursor() != cursor {
            cx.emit(InputEvent::Caret(self.state.cursor()));
        }
        cx.notify();
    }

    fn index_for_mouse(&self, position: Point<Pixels>) -> usize {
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
        let index = self.index_for_mouse(event.position);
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

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            let index = self.index_for_mouse(event.position);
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
        div()
            .w_full()
            .px(t.space.xl)
            .py(t.space.md)
            .rounded(t.radius.lg)
            .border(t.size.border)
            .border_color(t.color.border_strong)
            .bg(t.color.field)
            .text_color(t.color.text)
            .line_height(t.size.line)
            .child(TextElement::new(cx.entity()))
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .key_context(TEXT_INPUT)
            .track_focus(&self.focus)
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
            .on_action(cx.listener(|_, _: &Up, _, cx| cx.emit(InputEvent::ArrowUp)))
            .on_action(cx.listener(|_, _: &Down, _, cx| cx.emit(InputEvent::ArrowDown)))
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
