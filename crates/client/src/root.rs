//! Root view: receives the screens published by the engine, draws them, and
//! holds the input fields and the message thread list.

mod keyboard;

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{
    AppHandle, AppView, Field, FocusArrival, Intent, MainView, ModalView, SelectIntent,
    TitleBarView,
};
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Task, Window, div,
};

use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
#[cfg(feature = "measure")]
use crate::chat_list::ThreadScroll;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::admin_moves::ListMoves;
use crate::views::admin_roles::moves::RoleMoves;
use crate::views::attachments::{self, NearPictures, PictureCache};
use crate::views::launcher::Thumbnails;
use crate::views::queue::QueueScroll;
use crate::views::select::OpenList;
#[cfg(feature = "measure")]
use crate::views::thread_text::ThreadText;
use crate::views::{self, Ctx, Places};

/// Application window.
pub(crate) struct Root {
    view: Arc<AppView>,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    focus: FocusHandle,
    /// Message thread of the displayed chat.
    chat_list: ChatList,
    /// Focus to give at the next draw: a field, or the window
    /// itself when the screen has no field to activate (keystrokes must not
    /// go to a hidden field). The model decides it, Tab
    /// included (F71), and how it arrives there (F276).
    pending_focus: Option<(Option<Field>, FocusArrival)>,
    /// The focus to give comes from a name just closed, or left while its
    /// answer is awaited (F568).
    name_left: bool,
    /// Open list of the dropdowns, which takes the keyboard (F484).
    open_list: OpenList,
    /// Client log file.
    log_file: PathBuf,
    /// What the views record for what is drawn after the root.
    places: Places,
    /// Picture cache of the window: thumbnails, the GIF under the pointer,
    /// the image of the viewer (F240 to F242).
    pictures: Entity<PictureCache>,
    /// Pictures the thread drew (F240).
    near: NearPictures,
    /// Thumbnails of the launcher (F452).
    thumbnails: Thumbnails,
    /// Scroll of the queue in the right column (F562).
    queue_scroll: QueueScroll,
    /// Moves in the list of the "Canaux" tab (F581).
    list_moves: ListMoves,
    /// The same for the "Rôles" tab (F595).
    role_moves: RoleMoves,
    /// Backdrop of the window, for the preview of the theme (F494).
    backdrop: Entity<Backdrop>,
    _engine: AppHandle,
    _views: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    #[cfg(feature = "measure")]
    /// What the picture measures drive and read (T83): the thread's
    /// scroll, the picture cache, the pictures drawn.
    pub(crate) fn measured(&self) -> (gpui::ListState, Entity<PictureCache>, NearPictures) {
        let list = self.chat_list.state().clone();
        (list, self.pictures.clone(), self.near.clone())
    }

    #[cfg(feature = "measure")]
    /// The selection of the thread and what scrolls it (T233).
    pub(crate) fn measured_text(&self) -> (ThreadText, ThreadScroll) {
        let list = &self.chat_list;
        (list.text().clone(), list.thread_scroll())
    }

    pub(crate) fn new(
        engine: AppHandle,
        log_file: PathBuf,
        places: Places,
        backdrop: Entity<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let intents = Intents::new(engine.sender());
        let chat_list = ChatList::new(intents.clone());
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
        let pictures = PictureCache::new(cx.entity_id(), cx);
        let mut root = Self {
            view: Arc::clone(&first),
            intents,
            inputs,
            focus,
            chat_list,
            pending_focus: Some((first.focus, first.focus_arrival)),
            name_left: false,
            open_list: OpenList::new(cx.focus_handle()),
            log_file,
            places,
            pictures,
            near: NearPictures::default(),
            thumbnails: Thumbnails::default(),
            queue_scroll: QueueScroll::default(),
            list_moves: ListMoves::default(),
            role_moves: RoleMoves::default(),
            backdrop,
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
            .map(|input| cx.subscribe_in(input, window, Self::input_event))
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
                    root.intents.send(Intent::FieldLeft(field));
                }
            }));
        }
        // Full screen, maximised or restored window: the top row changes
        // (room for the system buttons, « restore » icon, F228). The root
        // is drawn cached, it redraws here.
        subscriptions.push(cx.observe_window_bounds(window, |_, _, cx| cx.notify()));
        // The open list of a dropdown is no longer drawn (its row is gone,
        // its values changed): nothing has the keyboard any more. The same for
        // the button of a video that goes away: the window takes it back. What
        // went from beside the composer (the cross of a file, an entry of the
        // menu of a message) gives it back to the composer, so that Escape
        // does not give up the message being edited.
        subscriptions.push(cx.on_focus_lost(window, |root, window, cx| {
            if root.view.open_select.is_some() {
                root.intents.send(Intent::Select(SelectIntent::Close));
            } else if root.view.focus == Some(Field::Composer) {
                root.pending_focus = Some((root.view.focus, FocusArrival::Placed));
                cx.notify();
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
            cx.notify();
        }
    }

    /// New screen published by the engine.
    fn show(&mut self, view: Arc<AppView>, cx: &mut Context<Self>) {
        if (view.focus, view.focus_revision) != (self.view.focus, self.view.focus_revision) {
            self.pending_focus = Some((view.focus, view.focus_arrival));
            self.name_left = self.view.focus == Some(Field::Rename);
            self.open_list.forget_focus();
        } else if view.open_select != self.view.open_select {
            self.pending_focus = Some((view.focus, FocusArrival::Placed));
        }
        for input in &self.inputs {
            input.update(cx, |input, cx| {
                if input.field() == Field::Rename {
                    let name = view.renaming.as_ref();
                    input.set_placeholder(name.map_or("", |name| &name.placeholder), cx);
                    let max = name.map(|name| name.max_chars);
                    input.limit_to(max.or(Field::Rename.max_chars()));
                }
                if let Some(field) = view.field(input.field()) {
                    input.sync(field, cx);
                }
                if let Some(label) = views::admin_lists::placeholder(input.field()) {
                    input.set_placeholder(label.text(view.lang), cx);
                }
                if let Some(text) = views::admin_members::placeholder(input.field(), view.lang) {
                    input.set_placeholder(text, cx);
                }
                if input.field() == Field::GifQuery {
                    input.set_placeholder(
                        disvoice_client_core::i18n::GifLabel::Search.text(view.lang),
                        cx,
                    );
                }
                if let (Field::Composer, MainView::Server(server)) = (input.field(), &view.main)
                    && let Some(chat) = server.chat()
                {
                    input.set_placeholder(&chat.composer.placeholder, cx);
                    input.set_list_open(chat.composer.arrows_choose());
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
                if let (Field::MemberQuery, Some(ModalView::MemberPicker(picker))) =
                    (input.field(), &view.modal)
                {
                    input.set_placeholder(&picker.placeholder, cx);
                }
            });
        }
        self.chat_list.follow(&view);
        let sources = attachments::sources(&view);
        self.pictures
            .update(cx, |pictures, _| pictures.set_sources(sources));
        // Theme decided by the model (F161, F162), applied to all
        // windows.
        theme::apply(&view.theme, cx);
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
        let name_left = std::mem::take(&mut self.name_left);
        match self.pending_focus.take() {
            Some(_) if self.view.open_select.is_some() => self.open_list.take_focus(window, cx),
            Some(_) if self.open_list.give_focus_back(window) => {}
            Some(_) if name_left && self.another_field_was_pressed(window, cx) => {}
            Some((Some(field), arrival)) => {
                if let Some(input) = self.input(field, cx).cloned() {
                    window.focus(&input.focus_handle(cx));
                    input.update(cx, |input, cx| input.arrive(arrival, cx));
                }
            }
            Some((None, _)) => window.focus(&self.focus),
            None => {}
        }
        self.chat_list.recheck_after_frame(window);
        // The pictures the previous draw did not ask for leave (T75).
        PictureCache::sweep(&self.pictures, window, cx);
        self.near.after_draw(window, &self.intents);
        let view = Arc::clone(&self.view);
        self.thumbnails.follow(view.launcher.as_ref(), window);
        let theme = theme::current(cx);
        // The views will record the places of the videos and of the player, and
        // the zones of the title bar.
        self.places.clear();
        self.list_moves.follow(&view);
        self.role_moves.follow_roles(&view);
        self.open_list.window.set(window.viewport_size());
        let ctx = Ctx {
            theme: &theme,
            lang: view.lang,
            intents: &self.intents,
            inputs: &self.inputs,
            chat_list: &self.chat_list,
            log_file: &self.log_file,
            video_places: &self.places.videos,
            player_place: &self.places.player,
            title_zones: &self.places.title,
            open_list: &self.open_list,
            pictures: &self.pictures,
            near: &self.near,
            thumbnails: &self.thumbnails,
            queue_scroll: &self.queue_scroll,
            list_moves: &self.list_moves,
            role_moves: &self.role_moves,
            backdrop: &self.backdrop,
        };
        self.keys(&view, cx)
            .relative()
            .flex()
            .size_full()
            .font_family(theme.font.ui)
            .text_color(theme.color.text)
            .text_size(theme.text.md)
            .children(screen(&view, &ctx, window, cx))
    }
}

/// Top row (F164, F220, F228), main part and call bar in voice (F166), with
/// a margin that shows the backdrop around the panels (F158), then what
/// goes on top: modal window, launcher of the shares, and the strip that
/// stands for the top row over them.
fn screen(view: &AppView, ctx: &Ctx, window: &Window, cx: &gpui::App) -> Vec<gpui::AnyElement> {
    // Nothing on top: the call view then shows the watched share
    // image; the same rule ([`AppView::covered`]) removes it from there (F185).
    if !view.covered() {
        return vec![panels(view, ctx, window, cx).into_any_element()];
    }
    // The administration page hides everything: nothing is drawn under it, so
    // that nothing there takes the keyboard (F575).
    let alone = matches!(view.modal, Some(ModalView::Admin(_)));
    let panels = (!alone).then(|| panels(view, ctx, window, cx).into_any_element());
    let viewer = view
        .image_viewer()
        .filter(|_| !alone)
        .map(|viewer| views::image_viewer::render(viewer, ctx, window, cx));
    let modal = view
        .modal
        .as_ref()
        .map(|modal| views::modals::render(modal, view, ctx, cx));
    let launcher = view
        .launcher
        .as_ref()
        .map(|launcher| views::launcher::render(launcher, ctx));
    // Over them all, the window still moves and keeps its buttons (F228).
    let frame = views::top_bar::frame(window, ctx);
    [panels, viewer, modal, launcher, frame]
        .into_iter()
        .flatten()
        .collect()
}

/// Top row, title bar of the window (F228), then main part and call bar.
fn panels(view: &AppView, ctx: &Ctx, window: &Window, cx: &gpui::App) -> gpui::Div {
    let t = ctx.theme;
    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(t.space.md)
        .px(t.space.md)
        .pb(t.space.md)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(views::main_area::render(view, ctx, cx)),
        )
        // In a server, the call bar is at the bottom of the center column,
        // aligned with the bottom of the channels and members (R1).
        .children(
            (!matches!(view.main, MainView::Server(_)))
                .then(|| views::call_bar::render(view, ctx))
                .flatten(),
        );
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(views::top_bar::render(view, ctx, window, cx))
        .child(body)
}
