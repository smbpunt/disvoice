//! Input field, single-line or multi-line (composer,
//! F197). Editing (caret, selection, composition, length limit,
//! paste cleaning, words, undo) is that of `TextField`,
//! in `client-core`; this widget translates keys and clicks, draws the
//! result and signals every change to the root view.

mod blink;
mod editing;
mod element;
mod ime;
mod lines_element;
mod multiline;
pub(crate) mod rows;

use std::ops::Range;

use disvoice_client_core::app::{
    CaretBlink, Field, FieldView, FocusArrival, FormatButton, TextField,
};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, ShapedLine,
    SharedString, Styled as _, Task, Window, div,
};

use crate::keys::{
    Backspace, Copy, Cut, Delete, Down, FocusNext, FocusPrevious, FormatBold, FormatItalic,
    INLINE_INPUT, Left, MULTILINE_INPUT, Newline, Paste, Right, SelectAll, SelectDown, SelectLeft,
    SelectRight, SelectUp, Submit, TEXT_INPUT, Up,
};
use crate::{keys, theme};
use element::TextElement;
use lines_element::LinesElement;
use multiline::{ArrowTarget, Extend, Lines, arrow_target, newline};
use rows::Direction;

/// What the field signals to the root view.
pub(crate) enum InputEvent {
    /// The text changed.
    Changed(String),
    /// Enter.
    Submit,
    /// Tab: the model picks the next field.
    FocusNext,
    /// Shift+Tab: the model picks the previous field.
    FocusPrevious,
    /// Up arrow: the model walks the proposed list, if there is one.
    ArrowUp,
    /// Down arrow: same, in the other direction.
    ArrowDown,
    /// The caret moved: its place, in bytes.
    Caret(usize),
    /// Toolbar button or shortcut (F195, F196), with the
    /// selection at that moment, in bytes: the model computes the effect.
    Format(FormatButton, Range<usize>),
}

/// Input field.
pub(crate) struct TextInput {
    field: Field,
    state: TextField,
    masked: bool,
    placeholder: SharedString,
    focus: FocusHandle,
    /// Last model revision taken into the field.
    applied: u64,
    /// Line drawn and its place, for clicks and input (single-line
    /// field).
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// Layout and scroll of the multi-line variant.
    lines: Lines,
    /// Proposed nicknames list open (F113): the up and down arrows
    /// go to it instead of moving the caret.
    list_open: bool,
    selecting: bool,
    /// Blinking of the caret (F275), whether it is drawn at this frame,
    /// and the timer of its next change.
    blink: CaretBlink,
    caret_shown: bool,
    blink_timer: Option<Task<()>>,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    /// Empty field, with the limit, the masking and the lines specific to the
    /// field.
    pub(crate) fn new(field: Field, cx: &mut Context<Self>) -> Self {
        Self {
            field,
            state: field.empty_text(),
            masked: field.masked(),
            placeholder: SharedString::default(),
            // Tab goes from these to the buttons between them (F572).
            focus: cx.focus_handle().tab_stop(among_buttons(field)),
            applied: 0,
            layout: None,
            bounds: None,
            lines: Lines::default(),
            list_open: false,
            selecting: false,
            blink: CaretBlink::new(cx.background_executor().now()),
            caret_shown: false,
            blink_timer: None,
        }
    }

    /// Edited field.
    pub(crate) fn field(&self) -> Field {
        self.field
    }

    /// Takes the model text if it rewrote it since, caret (and
    /// selection, after a formatting button) at the place it
    /// requests; `TextField::sync` decides the undo history.
    pub(crate) fn sync(&mut self, view: &FieldView, cx: &mut Context<Self>) {
        if view.revision > self.applied {
            self.applied = view.revision;
            self.state.sync(view);
            self.lines.changed();
            self.touch_caret(cx);
            cx.notify();
        }
    }

    /// Takes at most `max_chars` characters from now on (F568).
    pub(crate) fn limit_to(&mut self, max_chars: Option<usize>) {
        self.state.limit_to(max_chars);
    }

    /// The focus reached the field (F276): by Tab, its value is selected.
    pub(crate) fn arrive(&mut self, arrival: FocusArrival, cx: &mut Context<Self>) {
        self.change(cx, |state| state.arrive(arrival));
    }

    /// Placeholder text displayed when the field is empty.
    pub(crate) fn set_placeholder(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.placeholder != text {
            self.placeholder = SharedString::from(text.to_owned());
            cx.notify();
        }
    }

    /// Signals whether the proposed nicknames list is open (F113): the
    /// up and down arrows then go to it.
    pub(crate) fn set_list_open(&mut self, open: bool) {
        self.list_open = open;
    }

    /// Toolbar button or shortcut: passed along with the
    /// selection (F195, F196).
    pub(crate) fn format(&mut self, button: FormatButton, cx: &mut Context<Self>) {
        cx.emit(InputEvent::Format(button, self.state.selection()));
    }

    /// Changes the state and signals the new text if it changed, then the
    /// caret place if it changed or if the text changed.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut TextField)) {
        let before = self.state.text().to_owned();
        let cursor = self.state.cursor();
        edit(&mut self.state);
        self.lines.changed();
        self.touch_caret(cx);
        let changed = self.state.text() != before;
        if changed {
            cx.emit(InputEvent::Changed(self.state.text().to_owned()));
        }
        if changed || self.state.cursor() != cursor {
            cx.emit(InputEvent::Caret(self.state.cursor()));
        }
        cx.notify();
    }

    /// Up or down arrow, to the nicknames list or to the caret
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

    /// Formatting shortcut (F196): the button it gives.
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
        // A drag extends a single click only: after a double or triple
        // click, the slightest move would shrink the word or line.
        self.selecting = event.click_count <= 1;
        let index = self.index_for_mouse(event.position, window);
        self.change(cx, |state| {
            if event.modifiers.shift && event.click_count <= 1 {
                state.select_to(index);
            } else {
                state.click(index, event.click_count);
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
            self.change(cx, |state| state.paste(&text));
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.selection().is_empty() {
            // The text selected in the thread, if there is some (F560).
            cx.propagate();
        } else {
            self.copy_selection(cx);
        }
    }

    fn copy_selection(&self, cx: &App) {
        if !self.masked && !self.state.selection().is_empty() {
            let text = self.state.selected_text().to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
        if !self.masked {
            self.change(cx, TextField::erase_selection);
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

    /// Enter on a name changed in place: once per press. The key that opened
    /// the field may still be down (F568, F572).
    fn enter_once(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "enter" || event.keystroke.modifiers.modified() {
            return;
        }
        cx.stop_propagation();
        if !event.is_held {
            cx.emit(InputEvent::Submit);
        }
    }

    /// Keys specific to the multi-line variant (F196, F197).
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.blink_caret(window, cx);
        let base = div().w_full();
        let base = if self.state.is_multiline() {
            self.multiline_actions(base.key_context(MULTILINE_INPUT), cx)
        } else if self.field == Field::Rename {
            base.key_context(INLINE_INPUT)
                .on_key_down(cx.listener(Self::enter_once))
        } else {
            base.key_context(TEXT_INPUT)
        };
        self.editing_actions(base, cx)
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

/// The fields of the « Profil » tab, which the trashes of my links stand
/// between: Tab follows the order of the screen there, not that of the model.
fn among_buttons(field: Field) -> bool {
    matches!(
        field,
        Field::ProfileNickname | Field::ProfileTagline | Field::ProfileLink | Field::IdentityPath
    )
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
