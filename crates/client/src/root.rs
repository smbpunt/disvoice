//! Root view: receives the screens published by the engine, passes them to the
//! panels ([`Panels`]), which draw them, and holds the input fields and the
//! message thread list.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    AppHandle, AppView, Field, FocusArrival, Intent, MainView, ModalView, SelectIntent,
    TitleBarView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, KeyDownEvent, ModifiersChangedEvent, ParentElement as _, Render, Styled as _,
    Subscription, Task, Window, div,
};

use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::keys::{Cancel, FocusNext, FocusPrevious};
use crate::panels::{PanelKind, Panels, Places, Shared};
use crate::screen;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::views;
use crate::views::launcher::Thumbnails;
use crate::views::select::OpenList;

#[cfg(all(test, target_os = "macos"))]
mod tests;

/// Application window.
pub(crate) struct Root {
    view: Arc<AppView>,
    /// What the panels draw with, and what the root drives in it.
    shared: Rc<Shared>,
    panels: Panels,
    focus: FocusHandle,
    /// Focus to give at the next draw: a field, or the window
    /// itself when the screen has no field to activate (keystrokes must not
    /// go to a hidden field). The model decides it, Tab
    /// included (F71), and how it arrives there (F276).
    pending_focus: Option<(Option<Field>, FocusArrival)>,
    _engine: AppHandle,
    _views: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    /// What the picture measures drive and read (T83).
    #[cfg(feature = "measure")]
    pub(crate) fn measured(&self, cx: &gpui::App) -> crate::panels::Measured {
        self.panels.measured(cx)
    }

    pub(crate) fn new(
        engine: AppHandle,
        log_file: PathBuf,
        places: &Places,
        backdrop: Entity<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let intents = Intents::new(engine.sender());
        let inputs: Vec<Entity<TextInput>> = Field::ALL
            .into_iter()
            .map(|field| cx.new(|cx| TextInput::new(field, cx)))
            .collect();
        let mut subscriptions = Self::subscriptions(&inputs, window, cx);
        subscriptions.push(cx.observe(&backdrop, Self::backdrop_drawn));
        let mut views = engine.views();
        let first = views.borrow_and_update().clone();
        let stream = cx.spawn(async move |root, cx| {
            while views.changed().await.is_ok() {
                let view = views.borrow_and_update().clone();
                if root.update(cx, |root, cx| root.show(view, cx)).is_err() {
                    break;
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus);
        let shared = Rc::new(Shared {
            chat_list: ChatList::new(intents.clone()),
            intents,
            inputs,
            log_file,
            open_list: OpenList::new(cx.focus_handle()),
            thumbnails: Thumbnails::default(),
            backdrop,
        });
        let mut root = Self {
            view: Arc::clone(&first),
            panels: Panels::new(&first, &shared, places, cx),
            shared,
            focus,
            pending_focus: Some((first.focus, first.focus_arrival)),
            _engine: engine,
            _views: stream,
            _subscriptions: subscriptions,
        };
        root.show(first, cx);
        root
    }

    /// What the root listens to: its fields, and the window's bounds.
    fn subscriptions(
        inputs: &[Entity<TextInput>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut subscriptions: Vec<Subscription> = inputs
            .iter()
            .map(|input| cx.subscribe(input, Self::input_event))
            .collect();
        // The focus leaving a field (Tab, a click, the field no longer
        // drawn): a field of the profile saves (F376). Not when the window
        // itself goes to the background: GPUI then empties the focus path,
        // the window already marked inactive when it calls back.
        for input in inputs {
            let field = input.read(cx).field();
            let handle = input.read(cx).focus_handle(cx);
            subscriptions.push(cx.on_blur(&handle, window, move |root, window, _| {
                if window.is_window_active() {
                    root.shared.intents.send(Intent::FieldLeft(field));
                }
            }));
        }
        // Full screen, maximised or restored window: the top row changes
        // (room for the system buttons, « restore » icon, F228).
        subscriptions.push(cx.observe_window_bounds(window, |root, _, cx| root.redraw(cx)));
        // The open list of a dropdown is no longer drawn (its row is gone,
        // its values changed): nothing has the keyboard any more. The same for
        // the button of a video that goes away: the window takes it back.
        subscriptions.push(cx.on_focus_lost(window, |root, window, _| {
            if root.view.open_select.is_some() {
                let close = Intent::Select(SelectIntent::Close);
                root.shared.intents.send(close);
            } else {
                window.focus(&root.focus);
            }
        }));
        subscriptions
    }

    /// The backdrop draws again: so does its miniature, in the same frame. It
    /// may have just given back an image drawn there (F494).
    fn backdrop_drawn(&mut self, _: Entity<Backdrop>, cx: &mut Context<Self>) {
        if self.view.previews_theme() {
            let cover = self.panels.get(PanelKind::Cover).entity_id();
            gpui::App::notify(cx, cover);
        }
    }

    /// Everything is drawn again: something that is in no panel's part of the
    /// screen changed.
    fn redraw(&self, cx: &mut Context<Self>) {
        self.panels.redraw(cx);
        cx.notify();
    }

    /// Passes to the engine what the user types.
    fn input_event(
        &mut self,
        input: Entity<TextInput>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        let field = input.read(cx).field();
        let intent = match event {
            InputEvent::Changed(text) => Intent::Edit(field, text.clone()),
            InputEvent::Submit => Intent::Submit(field),
            InputEvent::FocusNext => Intent::FocusNext(field),
            InputEvent::FocusPrevious => Intent::FocusPrevious(field),
            InputEvent::ArrowUp => Intent::ArrowUp(field),
            InputEvent::ArrowDown => Intent::ArrowDown(field),
            InputEvent::Caret(caret) => Intent::Caret(field, *caret),
            InputEvent::Format(button, selection) => Intent::Format(*button, selection.clone()),
        };
        self.shared.intents.send(intent);
    }

    /// New screen published by the engine.
    fn show(&mut self, view: Arc<AppView>, cx: &mut Context<Self>) {
        if (view.focus, view.focus_revision) != (self.view.focus, self.view.focus_revision) {
            self.pending_focus = Some((view.focus, view.focus_arrival));
            self.shared.open_list.forget_focus();
        } else if view.open_select != self.view.open_select {
            self.pending_focus = Some((view.focus, FocusArrival::Placed));
        }
        self.sync_inputs(&view, cx);
        self.shared.chat_list.follow(&view);
        self.panels.follow(&view, cx);
        // Theme decided by the model (F161, F162), applied to all
        // windows.
        theme::apply(&view.theme, cx);
        let restyled = view.theme != self.view.theme || view.lang != self.view.lang;
        self.view = view;
        // The focus is given at the next draw: the field that gets it and the
        // one that loses it are drawn differently.
        if restyled || self.pending_focus.is_some() {
            self.panels.redraw(cx);
        }
        cx.notify();
    }

    /// The fields take the text and the placeholders of `view`.
    fn sync_inputs(&self, view: &AppView, cx: &mut Context<Self>) {
        for input in &self.shared.inputs {
            input.update(cx, |input, cx| {
                if let Some(field) = view.field(input.field()) {
                    input.sync(field, cx);
                }
                if let (Field::Composer, MainView::Server(server)) = (input.field(), &view.main)
                    && let Some(chat) = server.chat()
                {
                    input.set_placeholder(&chat.composer.placeholder, cx);
                    input.set_list_open(!chat.composer.suggestions.is_empty());
                }
                if let (Field::EmojiSearch, MainView::Server(server)) = (input.field(), &view.main)
                    && let Some(picker) = server.chat().and_then(|chat| chat.picker.as_ref())
                {
                    input.set_placeholder(&picker.placeholder, cx);
                }
                if let (Field::Search, TitleBarView::Search(bar)) = (input.field(), &view.title_bar)
                {
                    input.set_placeholder(&bar.placeholder, cx);
                }
                match (input.field(), &view.modal) {
                    (Field::MemberQuery, Some(ModalView::MemberPicker(picker))) => {
                        input.set_placeholder(&picker.placeholder, cx);
                    }
                    (Field::GroupName, Some(ModalView::GroupName(name))) => {
                        input.set_placeholder(&name.placeholder, cx);
                    }
                    _ => {}
                }
            });
        }
    }

    fn input(&self, field: Field, cx: &gpui::App) -> Option<&Entity<TextInput>> {
        let mut inputs = self.shared.inputs.iter();
        inputs.find(|input| input.read(cx).field() == field)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.give_focus(window, cx);
        let view = Arc::clone(&self.view);
        let window_height = &self.shared.open_list.window_height;
        window_height.set(window.viewport_size().height);
        self.panels.begin_draw(&view, window, cx);
        let theme = theme::current(cx);
        self.keys(&view, cx)
            .relative()
            .flex()
            .size_full()
            .font_family(theme.font.ui)
            .text_color(theme.color.text)
            .text_size(theme.text.md)
            .children(screen::render(&view, &self.panels, window, &theme))
    }
}

impl Root {
    /// Gives the focus the last screen asked for.
    fn give_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open_list = &self.shared.open_list;
        match self.pending_focus.take() {
            Some(_) if self.view.open_select.is_some() => open_list.take_focus(window, cx),
            Some(_) if open_list.give_focus_back(window) => {}
            Some((Some(field), arrival)) => {
                if let Some(input) = self.input(field, cx).cloned() {
                    window.focus(&input.focus_handle(cx));
                    input.update(cx, |input, cx| input.arrive(arrival, cx));
                }
            }
            Some((None, _)) => window.focus(&self.focus),
            None => {}
        }
    }

    /// The root element and the keys it takes: Esc, the push-to-talk key
    /// capture (F100), ← and → in the image viewer (F242).
    fn keys(&self, view: &AppView, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id("root")
            .key_context("Root")
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|root, _: &Cancel, _, _| root.shared.intents.send(Intent::Cancel)),
            )
            // From the window itself, Tab goes to the videos of the call view.
            .when(view.mosaic().is_some() && !view.covered(), |root| {
                root.on_action(|_: &FocusNext, window, _| window.focus_next())
                    .on_action(|_: &FocusPrevious, window, _| window.focus_prev())
            })
            // Push-to-talk key capture (F100): the root has the
            // focus, it receives the keyboard.
            .when(view.captures_input(), |root| {
                root.on_key_down(cx.listener(|root, event: &KeyDownEvent, _, cx| {
                    cx.stop_propagation();
                    root.shared.intents.send(views::settings::key_press(event));
                }))
                .on_modifiers_changed(cx.listener(
                    |root, event: &ModifiersChangedEvent, _, _| {
                        root.shared
                            .intents
                            .send(views::settings::held_modifiers(event));
                    },
                ))
            })
            .when(view.viewer_takes_keys(), |root| {
                root.on_key_down(views::image_viewer::on_key(self.shared.intents.clone()))
            })
    }
}
