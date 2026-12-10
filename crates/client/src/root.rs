//! Vue racine : reçoit les écrans publiés par le moteur, les dessine, et
//! tient les champs de saisie et la liste du fil des messages.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{AppHandle, AppView, Field, Intent, MainView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, KeyDownEvent, ModifiersChangedEvent, ParentElement as _, Render, Styled as _,
    Subscription, Task, Window, div,
};

use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::keys::Cancel;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::views::viewer::VideoSlot;
use crate::views::{self, Ctx};

/// Fenêtre de l'application.
pub(crate) struct Root {
    view: Arc<AppView>,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    focus: FocusHandle,
    /// Fil des messages du chat affiché.
    chat_list: ChatList,
    /// Focus à donner au prochain dessin : un champ, ou la fenêtre
    /// elle-même quand l'écran n'a pas de champ à activer (les frappes ne
    /// doivent pas aller à un champ caché). Le modèle le décide, Tab
    /// compris (F71).
    pending_focus: Option<Option<Field>>,
    /// Fichier des journaux du client.
    log_file: PathBuf,
    /// Place de l'image du partage dans la vue d'appel (F185).
    video_slot: VideoSlot,
    _engine: AppHandle,
    _views: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    pub(crate) fn new(
        engine: AppHandle,
        log_file: PathBuf,
        video_slot: VideoSlot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let intents = Intents::new(engine.sender());
        let chat_list = ChatList::new(intents.clone());
        let inputs: Vec<Entity<TextInput>> = Field::ALL
            .into_iter()
            .map(|field| cx.new(|cx| TextInput::new(field, cx)))
            .collect();
        let subscriptions = inputs
            .iter()
            .map(|input| cx.subscribe(input, Self::input_event))
            .collect();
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
        let mut root = Self {
            view: Arc::clone(&first),
            intents,
            inputs,
            focus,
            chat_list,
            pending_focus: Some(first.focus),
            log_file,
            video_slot,
            _engine: engine,
            _views: stream,
            _subscriptions: subscriptions,
        };
        root.show(first, cx);
        root
    }

    /// Transmet au moteur ce que l'utilisateur saisit.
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
        self.intents.send(intent);
    }

    /// Nouvel écran publié par le moteur.
    fn show(&mut self, view: Arc<AppView>, cx: &mut Context<Self>) {
        if (view.focus, view.focus_revision) != (self.view.focus, self.view.focus_revision) {
            self.pending_focus = Some(view.focus);
        }
        for input in &self.inputs {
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
                if let (Field::Search, MainView::Server(server)) = (input.field(), &view.main)
                    && let Some(chat) = server.chat()
                {
                    input.set_placeholder(&chat.search.placeholder, cx);
                }
            });
        }
        self.chat_list.follow(&view);
        // Thème décidé par le modèle (F161, F162), appliqué à toutes les
        // fenêtres.
        theme::apply(view.appearance, cx);
        self.view = view;
        cx.notify();
    }

    fn input(&self, field: Field, cx: &gpui::App) -> Option<&Entity<TextInput>> {
        self.inputs
            .iter()
            .find(|input| input.read(cx).field() == field)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.pending_focus.take() {
            Some(Some(field)) => {
                if let Some(input) = self.input(field, cx) {
                    window.focus(&input.focus_handle(cx));
                }
            }
            Some(None) => window.focus(&self.focus),
            None => {}
        }
        self.chat_list.recheck_after_frame(window);
        let view = Arc::clone(&self.view);
        let theme = theme::current(cx);
        // La vue d'appel relèvera la place de l'image si elle la dessine.
        self.video_slot.clear();
        let ctx = Ctx {
            theme: &theme,
            lang: view.lang,
            intents: &self.intents,
            inputs: &self.inputs,
            chat_list: self.chat_list.state(),
            log_file: &self.log_file,
            video_slot: &self.video_slot,
        };
        div()
            .id("root")
            .key_context("Root")
            .track_focus(&self.focus)
            .on_action(cx.listener(|root, _: &Cancel, _, _| root.intents.send(Intent::Cancel)))
            // Saisie de la touche de push-to-talk (F100) : la racine a le
            // focus, elle reçoit le clavier.
            .when(view.captures_input(), |root| {
                root.on_key_down(cx.listener(|root, event: &KeyDownEvent, _, cx| {
                    cx.stop_propagation();
                    root.intents.send(views::settings::key_press(event));
                }))
                .on_modifiers_changed(cx.listener(
                    |root, event: &ModifiersChangedEvent, _, _| {
                        root.intents.send(views::settings::held_modifiers(event));
                    },
                ))
            })
            .relative()
            .flex()
            .size_full()
            .font_family(theme.font.ui)
            .text_color(theme.color.text)
            .text_size(theme.text.md)
            .children(screen(&view, &ctx, cx))
    }
}

/// Barre du haut hors d'un serveur (F164), partie principale et barre
/// d'appel en vocal (F166), avec une marge qui laisse voir le fond autour
/// des panneaux (F158), puis ce qui passe par-dessus : fenêtre modale et
/// sélecteur de source du partage.
fn screen(view: &AppView, ctx: &Ctx, cx: &gpui::App) -> Vec<gpui::AnyElement> {
    let panels = panels(view, ctx, cx).into_any_element();
    // Rien par-dessus : la vue d'appel montre alors l'image du partage
    // regardé ; la même règle ([`AppView::covered`]) l'en retire (F185).
    if !view.covered() {
        return vec![panels];
    }
    let modal = view
        .modal
        .as_ref()
        .map(|modal| views::modals::render(modal, ctx, cx));
    let picker = view
        .share
        .picker
        .as_ref()
        .map(|picker| views::share_picker::render(picker, ctx));
    [Some(panels), modal, picker]
        .into_iter()
        .flatten()
        .collect()
}

/// Barre du haut, partie principale et barre d'appel.
fn panels(view: &AppView, ctx: &Ctx, cx: &gpui::App) -> gpui::Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(t.space.md)
        .p(t.space.md)
        .children(
            view.tab
                .map(|open| views::top_bar::render(open, view.me.as_ref(), ctx)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(views::main_area::render(view, ctx, cx)),
        )
        // Dans un serveur, la barre d'appel est au bas de la colonne du
        // centre, alignée sur le bas des salons et des membres (R1).
        .children(
            (!matches!(view.main, MainView::Server(_)))
                .then(|| views::call_bar::render(view, ctx))
                .flatten(),
        )
}
