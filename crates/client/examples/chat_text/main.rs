//! Prototype jetable de la V1.5 (T56) : texte riche, saisie à plusieurs
//! lignes et emojis dans GPUI 0.2.2.
//!
//! ```text
//! cargo run --release -p disvoice-client --example chat_text -- \
//!     --theme light --thread plain --italic geist --measure
//! ```
//!
//! Essais : (a) fil de 300 messages mêlant les 8 mises en forme ; (b) saisie
//! à plusieurs lignes sur `TextField` de `client-core` ; (c) sélecteur
//! d'emojis avec recherche ; (d) saut à un message. Sans `--measure`, la
//! fenêtre reste ouverte pour un essai à la main (F2 ouvre le sélecteur).

mod composer;
mod doc;
mod measure;
mod picker;
mod picker_mem;
mod rich;

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use clap::Parser;
use gpui::{
    AnyElement, App, AppContext as _, Application, Bounds, Context, Entity, Focusable as _, Hsla,
    InteractiveElement as _, IntoElement, KeyBinding, ListAlignment, ListState, ParentElement as _,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window,
    WindowBounds, WindowOptions, actions, canvas, div, list, prelude::FluentBuilder as _, px, rgb,
    rgba, size,
};

use composer::Composer;
use picker::{Picker, PickerKind};
use rich::{Shared, ThreadData};

actions!(
    chat_text,
    [
        Up,
        Down,
        Left,
        Right,
        SelectUp,
        SelectDown,
        SelectLeft,
        SelectRight,
        Backspace,
        Newline,
        TogglePicker
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    Light,
    Dark,
}

/// Fil : conteneur défilant ordinaire, ou liste virtualisée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ThreadKind {
    Plain,
    List,
}

/// Cas de mémoire du sélecteur, chacun dans un processus neuf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum PickerCase {
    /// La plus grande catégorie seule, parcourue.
    Largest,
    /// Recherche seule : dix recherches, résultats parcourus.
    Search,
    /// Toutes les catégories parcourues.
    All,
    /// Toutes les catégories, sélecteur détruit, attente, puis recréé.
    Reopen,
}

/// Saut dans la liste : `scroll_to_reveal_item`, ou message en haut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Jump {
    Reveal,
    Top,
}

/// Italique : style italique demandé à Geist sans fichier italique,
/// fichier Geist Italic de la release officielle, ou italique de la police
/// du système.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Italic {
    Geist,
    GeistFile,
    System,
}

#[derive(Parser, Clone, Debug)]
pub struct Args {
    #[arg(long, value_enum, default_value = "light")]
    pub theme: Mode,
    #[arg(long, value_enum, default_value = "plain")]
    pub thread: ThreadKind,
    /// Messages affichés au plus (les derniers) ; 0 : tous.
    #[arg(long, default_value_t = 0)]
    pub limit: usize,
    #[arg(long, value_enum, default_value = "geist")]
    pub italic: Italic,
    /// Famille de la police du code (Geist Mono est embarquée).
    #[arg(long, default_value = "Geist Mono")]
    pub mono_family: String,
    #[arg(long, value_enum, default_value = "grid")]
    pub picker: PickerKind,
    #[arg(long, value_enum, default_value = "reveal")]
    pub jump: Jump,
    #[arg(long, default_value_t = 300)]
    pub messages: usize,
    #[arg(long)]
    pub measure: bool,
    /// Capture de la fenêtre (PNG), par `screencapture -l`.
    #[arg(long)]
    pub shot: Option<PathBuf>,
    /// Rang de l'écran (liste de GPUI) ; par défaut un écran secondaire.
    #[arg(long)]
    pub display: Option<usize>,
    /// Essais à faire, parmi `abcd` (tous par défaut).
    #[arg(long)]
    pub only: Option<String>,
    /// Cas de mémoire du sélecteur, mesuré seul (essai c).
    #[arg(long, value_enum)]
    pub picker_case: Option<PickerCase>,
    /// Graine du fil et du brouillon.
    #[arg(long, default_value_t = 7)]
    pub seed: u64,
}

/// Couleurs du prototype, reprises du thème de la V1.4 quand il les a.
#[derive(Clone, Debug)]
pub struct Palette {
    pub bg: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub border: Hsla,
    pub field: Hsla,
    pub raised: Hsla,
    pub hover: Hsla,
    pub selection: Hsla,
    pub code_bg: Hsla,
    pub code_text: Hsla,
    pub link: Hsla,
    pub mention_fg: Hsla,
    pub mention_bg: Hsla,
    pub quote_bar: Hsla,
    pub spoiler: Hsla,
    pub spoiler_open: Hsla,
    pub highlight: Hsla,
}

impl Palette {
    pub fn new(mode: Mode) -> Self {
        let c = |v: u32| -> Hsla { rgb(v).into() };
        let a = |v: u32| -> Hsla { rgba(v).into() };
        match mode {
            Mode::Light => Self {
                bg: c(0xF4F2EE),
                text: c(0x15161A),
                muted: c(0x5A5F73),
                border: a(0x15161A1F),
                field: a(0xFFFFFFB3),
                raised: c(0xFFFFFF),
                hover: a(0x15161A0D),
                selection: a(0xE2552F40),
                code_bg: a(0x15161A12),
                code_text: c(0x2A2D38),
                link: c(0xB23A17),
                mention_fg: c(0x2E3C82),
                mention_bg: c(0xDDE3F8),
                quote_bar: a(0x15161A33),
                spoiler: c(0x5A5F73),
                spoiler_open: a(0x15161A14),
                highlight: a(0xE2552F1F),
            },
            Mode::Dark => Self {
                bg: c(0x16171D),
                text: c(0xF2F1EE),
                muted: c(0xA3A7B8),
                border: a(0xFFFFFF1F),
                field: a(0x20212AB3),
                raised: c(0x20212A),
                hover: a(0xFFFFFF0F),
                selection: a(0xE2552F59),
                code_bg: a(0xFFFFFF14),
                code_text: c(0xDADCE4),
                link: c(0xF08A68),
                mention_fg: c(0xB7C3F5),
                mention_bg: c(0x232C52),
                quote_bar: a(0xFFFFFF38),
                spoiler: c(0xA3A7B8),
                spoiler_open: a(0xFFFFFF1A),
                highlight: a(0xE2552F2E),
            },
        }
    }
}

/// Familles de polices utilisées par le dessin.
#[derive(Clone, Debug)]
pub struct Fonts {
    pub body: SharedString,
    pub italic_family: SharedString,
    pub mono: SharedString,
}

/// Geist de l'application (trois graisses, sans italique).
const GEIST: [&[u8]; 3] = [
    include_bytes!("../../assets/fonts/geist-regular.ttf"),
    include_bytes!("../../assets/fonts/geist-medium.ttf"),
    include_bytes!("../../assets/fonts/geist-semibold.ttf"),
];

/// Geist Mono Regular statique et Geist Italic statique, de la release
/// officielle v1.9.2 de `vercel/geist-font` (licence OFL, `fonts/OFL.txt`).
const GEIST_MONO: &[u8] = include_bytes!("fonts/GeistMono-Regular.ttf");
const GEIST_ITALIC: &[u8] = include_bytes!("fonts/Geist-Italic.ttf");

/// Compteurs d'images : passages dans `render` et dans `paint`.
#[derive(Default)]
pub struct Probe {
    pub renders: Cell<u64>,
    pub paints: Cell<u64>,
    /// Instant de chaque dessin, et début du `render` qui l'a précédé.
    pub stamps: RefCell<Vec<(Instant, Instant)>>,
    pub render_start: Cell<Option<Instant>>,
}

pub struct Proto {
    pub args: Args,
    pub probe: Rc<Probe>,
    pub data: Shared,
    pub scroll: ScrollHandle,
    pub list: ListState,
    /// Premier message affiché (fil borné).
    pub first: usize,
    pub shown: usize,
    /// Place du fil au dernier dessin.
    pub viewport: Rc<Cell<Bounds<gpui::Pixels>>>,
    pub composer: Entity<Composer>,
    pub picker: Option<Entity<Picker>>,
    _measure: Option<Task<()>>,
}

impl Proto {
    fn new(args: Args, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palette = Palette::new(args.theme);
        let fonts = Fonts {
            body: "Geist".into(),
            italic_family: match args.italic {
                Italic::Geist | Italic::GeistFile => "Geist".into(),
                Italic::System => ".SystemUIFont".into(),
            },
            mono: args.mono_family.clone().into(),
        };
        let data = Rc::new(RefCell::new(ThreadData {
            messages: Vec::new(),
            palette: palette.clone(),
            fonts,
            revealed: HashSet::new(),
            highlight: None,
            layouts: HashMap::new(),
            pending: HashMap::new(),
            placed: HashMap::new(),
            hits: Vec::new(),
            frame: 0,
        }));
        let composer = cx.new(|cx| Composer::new(palette, "Geist".into(), cx));
        let mut this = Self {
            args: args.clone(),
            probe: Rc::new(Probe::default()),
            data,
            scroll: ScrollHandle::new(),
            list: ListState::new(0, ListAlignment::Bottom, px(400.)),
            first: 0,
            shown: 0,
            viewport: Rc::new(Cell::new(Bounds::default())),
            composer,
            picker: None,
            _measure: None,
        };
        if args.measure {
            this._measure = Some(measure::start(window, cx));
        } else {
            this.load(cx);
            let focus = this.composer.focus_handle(cx);
            window.focus(&focus);
        }
        this
    }

    /// Charge le fil (300 messages par défaut), en bas.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let messages = doc::thread(self.args.messages, self.args.seed);
        let count = messages.len();
        self.first = if self.args.limit > 0 {
            count.saturating_sub(self.args.limit)
        } else {
            0
        };
        self.shown = count - self.first;
        self.data.borrow_mut().messages = messages;
        self.list.reset(self.shown);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Fait défiler le fil de `dy` (positif : vers le bas du contenu).
    pub fn scroll_by(&mut self, dy: f32) {
        match self.args.thread {
            ThreadKind::List => {
                // En bas, l'alignement `Bottom` garde un haut logique vide
                // (`None`) : `scroll_by` part alors de « après le dernier
                // message » et le dessin suivant revient en bas. On pose
                // d'abord le haut réellement affiché, lu sur la place des
                // messages au dernier dessin.
                if self.list.logical_scroll_top().item_ix >= self.shown
                    && let Some(top) = self.visible_top()
                {
                    self.list.scroll_to(top);
                }
                self.list.scroll_by(px(dy));
            }
            ThreadKind::Plain => {
                let mut o = self.scroll.offset();
                let max = self.scroll.max_offset().height;
                o.y = (o.y - px(dy)).clamp(-max, px(0.));
                self.scroll.set_offset(o);
            }
        }
    }

    /// Haut du fil affiché au dernier dessin : message coupé par le haut de
    /// la zone, et décalage dans ce message.
    pub fn visible_top(&self) -> Option<gpui::ListOffset> {
        let zone = self.list.viewport_bounds();
        let d = self.data.borrow();
        d.placed
            .iter()
            .filter(|(_, (f, b))| *f == d.frame && b.top() <= zone.top() && b.bottom() > zone.top())
            .map(|(ix, (_, b))| gpui::ListOffset {
                item_ix: ix - self.first,
                offset_in_item: zone.top() - b.top(),
            })
            .next()
    }

    /// Haut du fil.
    pub fn scroll_top(&mut self) {
        match self.args.thread {
            ThreadKind::List => self.list.scroll_to(gpui::ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            }),
            ThreadKind::Plain => self.scroll.set_offset(gpui::point(px(0.), px(0.))),
        }
    }

    /// Saut au message `ix` (indice dans le fil complet), mis en évidence.
    pub fn jump(&mut self, ix: usize, cx: &mut Context<Self>) {
        let local = ix.saturating_sub(self.first);
        match self.args.thread {
            ThreadKind::List => match self.args.jump {
                Jump::Reveal => self.list.scroll_to_reveal_item(local),
                // Position logique : le message en haut du fil, sans
                // dépendre des hauteurs des messages pas encore mesurés.
                Jump::Top => self.list.scroll_to(gpui::ListOffset {
                    item_ix: local,
                    offset_in_item: px(0.),
                }),
            },
            ThreadKind::Plain => self.scroll.scroll_to_item(local),
        }
        self.data.borrow_mut().highlight = Some(ix);
        cx.notify();
    }

    pub fn toggle_picker(&mut self, cx: &mut Context<Self>) {
        if self.picker.take().is_none() {
            let palette = self.data.borrow().palette.clone();
            let kind = self.args.picker;
            self.picker = Some(cx.new(|_| Picker::new(palette, kind)));
        }
        cx.notify();
    }

    fn thread(&self) -> AnyElement {
        let first = self.first;
        match self.args.thread {
            ThreadKind::List => {
                let data = self.data.clone();
                list(self.list.clone(), move |i, _, _| {
                    rich::message(&data, first + i)
                })
                .size_full()
                .into_any_element()
            }
            ThreadKind::Plain => div()
                .id("thread")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .children((0..self.shown).map(|i| rich::message(&self.data, first + i)))
                .into_any_element(),
        }
    }
}

impl Render for Proto {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let probe = self.probe.clone();
        probe.renders.set(probe.renders.get() + 1);
        probe.render_start.set(Some(Instant::now()));
        self.data.borrow_mut().frame += 1;
        let p = self.data.borrow().palette.clone();
        let viewport = self.viewport.clone();
        let composer = self.composer.clone();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .font_family("Geist")
            .text_size(px(14.))
            .line_height(px(20.))
            .key_context("chat_text")
            .on_action(cx.listener(|this, _: &TogglePicker, _, cx| this.toggle_picker(cx)))
            .on_action(cx.listener(move |_, a: &Up, _, cx| key(&composer, a, cx)))
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &Down, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &SelectUp, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &SelectDown, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &Left, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &Right, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &SelectLeft, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &SelectRight, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &Backspace, _, cx| key(&c, a, cx))
            })
            .on_action({
                let c = self.composer.clone();
                cx.listener(move |_, a: &Newline, _, cx| key(&c, a, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.thread())
                    .child(
                        canvas(move |bounds, _, _| viewport.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    ),
            )
            .child(self.composer.clone())
            .when_some(self.picker.clone(), |d, picker| d.child(picker))
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, _, _| {
                        probe.paints.set(probe.paints.get() + 1);
                        let now = Instant::now();
                        let start = probe.render_start.get().unwrap_or(now);
                        probe.stamps.borrow_mut().push((now, start));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }
}

/// Touche de la saisie, pour l'essai à la main.
fn key<A: 'static>(composer: &Entity<Composer>, action: &A, cx: &mut App) {
    let any = action as &dyn std::any::Any;
    composer.update(cx, |c, cx| {
        if any.is::<Up>() {
            c.vertical(-1, false)
        } else if any.is::<Down>() {
            c.vertical(1, false)
        } else if any.is::<SelectUp>() {
            c.vertical(-1, true)
        } else if any.is::<SelectDown>() {
            c.vertical(1, true)
        } else if any.is::<Left>() {
            c.edit(|f| f.move_left())
        } else if any.is::<Right>() {
            c.edit(|f| f.move_right())
        } else if any.is::<SelectLeft>() {
            c.edit(|f| f.select_left())
        } else if any.is::<SelectRight>() {
            c.edit(|f| f.select_right())
        } else if any.is::<Backspace>() {
            c.edit(|f| f.backspace())
        } else if any.is::<Newline>() {
            c.edit(|f| f.replace(None, &composer::LS.to_string()))
        }
        cx.notify();
    });
}

fn main() {
    let args = Args::parse();
    Application::new().run(move |cx: &mut App| {
        let mut fonts: Vec<Cow<'static, [u8]>> = GEIST.iter().map(|b| Cow::Borrowed(*b)).collect();
        fonts.push(Cow::Borrowed(GEIST_MONO));
        if args.italic == Italic::GeistFile {
            fonts.push(Cow::Borrowed(GEIST_ITALIC));
        }
        if let Err(error) = cx.text_system().add_fonts(fonts) {
            println!("polices refusées : {error:#}");
        }
        cx.bind_keys([
            KeyBinding::new("up", Up, Some("chat_text")),
            KeyBinding::new("down", Down, Some("chat_text")),
            KeyBinding::new("shift-up", SelectUp, Some("chat_text")),
            KeyBinding::new("shift-down", SelectDown, Some("chat_text")),
            KeyBinding::new("left", Left, Some("chat_text")),
            KeyBinding::new("right", Right, Some("chat_text")),
            KeyBinding::new("shift-left", SelectLeft, Some("chat_text")),
            KeyBinding::new("shift-right", SelectRight, Some("chat_text")),
            KeyBinding::new("backspace", Backspace, Some("chat_text")),
            KeyBinding::new("shift-enter", Newline, Some("chat_text")),
            KeyBinding::new("f2", TogglePicker, Some("chat_text")),
        ]);
        // GPUI arrête de dessiner une fenêtre entièrement couverte
        // (`windowDidChangeOcclusionState`). Sans activer l'application (le
        // clavier resterait pris), la fenêtre est un panneau non activant
        // au-dessus des autres (`WindowKind::PopUp`), sur un écran
        // secondaire si possible.
        let primary = cx.primary_display().map(|d| d.id());
        let displays = cx.displays();
        let display = match args.display {
            Some(i) => displays.get(i).cloned(),
            None => displays
                .iter()
                .rev()
                .find(|d| Some(d.id()) != primary)
                .or(displays.first())
                .cloned(),
        };
        if let Some(d) = &display {
            println!("ecran {:?} {:?}", d.id(), d.bounds());
        }
        let display_id = display.map(|d| d.id());
        let bounds = Bounds::centered(display_id, size(px(1440.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Pas de prise du clavier : Bastien utilise la machine.
            focus: false,
            kind: gpui::WindowKind::PopUp,
            display_id,
            ..WindowOptions::default()
        };
        let args = args.clone();
        if let Err(error) = cx.open_window(options, |window, cx| {
            cx.new(|cx| Proto::new(args, window, cx))
        }) {
            println!("fenêtre impossible à ouvrir : {error}");
            cx.quit();
        }
    });
}
