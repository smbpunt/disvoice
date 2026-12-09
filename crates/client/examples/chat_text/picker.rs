//! Sélecteur d'emojis : toute la table de la crate `emojis` (teinte de
//! base seulement, F209), recherche par nom et nom court, grille
//! virtualisée (`uniform_list`, une rangée par élément).

use std::rc::Rc;

use disvoice_client_core::app::TextField;
use gpui::{
    App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollStrategy,
    SharedString, Styled as _, UniformListScrollHandle, Window, div, prelude::FluentBuilder as _,
    px, uniform_list,
};

use crate::Palette;

/// Emojis par rangée.
pub const COLS: usize = 9;
/// Côté d'une case.
pub const CELL: f32 = 40.;

/// Comment la grille est montrée (replis du tableau).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum PickerKind {
    /// Toute la table dans une grille virtualisée.
    Grid,
    /// Une catégorie affichée à la fois.
    Category,
    /// Recherche seule : rien tant que la recherche est vide.
    Search,
}

pub struct Picker {
    pub query: TextField,
    pub palette: Palette,
    all: Rc<Vec<(&'static str, String)>>,
    pub shown: Rc<Vec<&'static str>>,
    pub scroll: UniformListScrollHandle,
    kind: PickerKind,
    group: usize,
}

impl Picker {
    pub fn new(palette: Palette, kind: PickerKind) -> Self {
        // Texte cherché : nom et noms courts, en minuscules.
        let all: Vec<(&'static str, String)> = emojis::iter()
            .map(|e| {
                let mut key = e.name().to_lowercase();
                for code in e.shortcodes() {
                    key.push(' ');
                    key.push_str(code);
                }
                (e.as_str(), key)
            })
            .collect();
        let mut this = Self {
            query: TextField::new(Some(100)),
            palette,
            all: Rc::new(all),
            shown: Rc::new(Vec::new()),
            scroll: UniformListScrollHandle::new(),
            kind,
            group: 0,
        };
        this.filter();
        this
    }

    /// Nombre d'emojis de la table.
    pub fn total(&self) -> usize {
        self.all.len()
    }

    pub fn rows(&self) -> usize {
        self.shown.len().div_ceil(COLS)
    }

    /// Recalcule la liste montrée à partir de la recherche.
    pub fn filter(&mut self) {
        let q = self.query.text().trim().to_lowercase();
        let shown: Vec<&'static str> = if q.is_empty() {
            match self.kind {
                PickerKind::Grid => self.all.iter().map(|(e, _)| *e).collect(),
                PickerKind::Search => Vec::new(),
                PickerKind::Category => emojis::Group::iter()
                    .nth(self.group)
                    .map(|g| {
                        g.emojis()
                            .filter(|e| {
                                e.skin_tone().is_none_or(|t| t == emojis::SkinTone::Default)
                            })
                            .map(|e| e.as_str())
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        } else {
            self.all
                .iter()
                .filter(|(_, key)| key.contains(&q))
                .map(|(e, _)| *e)
                .collect()
        };
        self.shown = Rc::new(shown);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Nombre de catégories (repli « une catégorie à la fois »).
    pub fn groups(&self) -> usize {
        match self.kind {
            PickerKind::Grid | PickerKind::Search => 1,
            PickerKind::Category => emojis::Group::iter().count(),
        }
    }

    /// Catégorie la plus fournie (rang, nombre d'emojis de teinte de base).
    pub fn largest_group(&mut self) -> (usize, usize) {
        let mut best = (0, 0);
        for g in 0..self.groups() {
            self.set_group(g);
            if self.shown.len() > best.1 {
                best = (g, self.shown.len());
            }
        }
        best
    }

    /// Catégorie affichée (repli « une catégorie à la fois »).
    pub fn set_group(&mut self, group: usize) {
        self.group = group;
        self.filter();
    }

    /// Touche tapée dans la recherche (chemin de la méthode de saisie).
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.query.replace(None, text);
        self.filter();
        cx.notify();
    }

    pub fn backspace(&mut self, cx: &mut Context<Self>) {
        self.query.backspace();
        self.filter();
        cx.notify();
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette.clone();
        let shown = self.shown.clone();
        let rows = self.rows();
        let query: SharedString = if self.query.text().is_empty() {
            "Rechercher un emoji".into()
        } else {
            self.query.text().to_string().into()
        };
        let empty = self.query.text().is_empty();
        let hover = p.hover;
        div()
            .absolute()
            .right(px(40.))
            .bottom(px(90.))
            .w(px(CELL * COLS as f32 + 24.))
            .h(px(420.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.border)
            .bg(p.raised)
            .shadow_lg()
            .child(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .bg(p.field)
                    .border_1()
                    .border_color(p.border)
                    .when(empty, |d| d.text_color(p.muted))
                    .child(query),
            )
            .child(
                uniform_list(
                    "emoji-grid",
                    rows,
                    move |range, _: &mut Window, _: &mut App| {
                        range
                            .map(|row| {
                                let cells = (row * COLS..((row + 1) * COLS).min(shown.len()))
                                    .map(|i| shown[i]);
                                div().flex().children(cells.map(|e| {
                                    div()
                                        .size(px(CELL))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.))
                                        .text_size(px(emoji_size()))
                                        .line_height(px(CELL))
                                        .hover(move |s| s.bg(hover))
                                        .child(e)
                                }))
                            })
                            .collect()
                    },
                )
                .track_scroll(self.scroll.clone())
                .flex_1(),
            )
    }
}

/// Taille des emojis de la grille (`EMOJI_SIZE`, 24 par défaut), pour
/// mesurer si la mémoire dépend de la taille.
fn emoji_size() -> f32 {
    std::env::var("EMOJI_SIZE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24.)
}
