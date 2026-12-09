//! Vue racine : reçoit les écrans publiés par le moteur, les dessine, et
//! tient les champs de saisie et le défilement des messages.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppHandle, AppView, ChannelId, Field, Intent, MainView, MessageId,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, KeyDownEvent, ModifiersChangedEvent, ParentElement as _, Render, ScrollHandle,
    Styled as _, Subscription, Task, Window, div, px,
};

use crate::intents::Intents;
use crate::keys::Cancel;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::views::viewer::VideoSlot;
use crate::views::{self, Ctx};

/// Distance au bas de la liste des messages, en points, sous laquelle un
/// nouveau message la fait défiler.
const FOLLOW_MARGIN: f32 = 48.;

/// Fenêtre de l'application.
pub(crate) struct Root {
    view: Arc<AppView>,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    focus: FocusHandle,
    messages_scroll: ScrollHandle,
    /// Canal affiché et son dernier message, pour suivre les nouveaux.
    anchor: Option<Anchor>,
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
            messages_scroll: ScrollHandle::new(),
            anchor: None,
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
                }
            });
        }
        self.follow_new_messages(&view);
        // Thème décidé par le modèle (F161, F162), appliqué à toutes les
        // fenêtres.
        theme::apply(view.appearance, cx);
        self.view = view;
        cx.notify();
    }

    /// Fait défiler vers le bas quand un autre canal s'affiche, ou quand un
    /// message arrive alors que l'on est déjà en bas de la liste.
    fn follow_new_messages(&mut self, view: &AppView) {
        let anchor = anchor(view);
        let switched = anchor.map(|a| (a.0, a.1)) != self.anchor.map(|a| (a.0, a.1));
        if switched || (anchor != self.anchor && self.at_bottom()) {
            self.messages_scroll.scroll_to_bottom();
        }
        self.anchor = anchor;
    }

    fn at_bottom(&self) -> bool {
        let below = self.messages_scroll.max_offset().height + self.messages_scroll.offset().y;
        below <= px(FOLLOW_MARGIN)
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
        let view = Arc::clone(&self.view);
        let theme = theme::current(cx);
        // La vue d'appel relèvera la place de l'image si elle la dessine.
        self.video_slot.clear();
        let ctx = Ctx {
            theme: &theme,
            lang: view.lang,
            intents: &self.intents,
            inputs: &self.inputs,
            messages_scroll: &self.messages_scroll,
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

/// Serveur, canal et dernier message affichés.
type Anchor = (ServerId, ChannelId, Option<MessageId>);

fn anchor(view: &AppView) -> Option<Anchor> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let chat = server.chat()?;
    let last = chat.messages.last().map(|message| message.id);
    Some((server.id, chat.id, last))
}
