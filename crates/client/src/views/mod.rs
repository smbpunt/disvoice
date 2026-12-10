//! Vues : une fonction de rendu par partie de l'écran, qui dessine ce que
//! le modèle a calculé et transmet les clics en actions.

pub(crate) mod about;
pub(crate) mod admin;
pub(crate) mod admin_lists;
pub(crate) mod admin_members;
pub(crate) mod appearance;
pub(crate) mod audio_settings;
pub(crate) mod call;
pub(crate) mod call_bar;
pub(crate) mod call_share;
pub(crate) mod channels;
pub(crate) mod chat;
pub(crate) mod composer;
pub(crate) mod controls;
pub(crate) mod emoji_picker;
pub(crate) mod home;
pub(crate) mod home_calm;
pub(crate) mod home_cards;
pub(crate) mod identity;
pub(crate) mod logs;
pub(crate) mod main_area;
pub(crate) mod members;
pub(crate) mod message;
pub(crate) mod message_actions;
pub(crate) mod modals;
pub(crate) mod moderation;
pub(crate) mod participants;
pub(crate) mod pins;
pub(crate) mod reactions;
mod replies;
pub(crate) mod rich_text;
pub(crate) mod search_results;
pub(crate) mod servers;
pub(crate) mod settings;
pub(crate) mod share_picker;
pub(crate) mod share_window;
pub(crate) mod shortcuts;
pub(crate) mod side_panel;
pub(crate) mod slider;
#[cfg(test)]
mod tests;
pub(crate) mod top_bar;
pub(crate) mod user_panel;
pub(crate) mod video;
pub(crate) mod viewer;
pub(crate) mod viewer_window;
pub(crate) mod widgets;
pub(crate) mod window_controls;

use std::path::Path;

use disvoice_client_core::app::Field;
use disvoice_client_core::i18n::Lang;
use gpui::{AnyElement, Entity, IntoElement as _};

use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme::Theme;

/// Ce dont les vues ont besoin en plus de l'écran à dessiner.
pub(crate) struct Ctx<'a> {
    /// Thème appliqué (F156) : toute valeur de style en vient.
    pub(crate) theme: &'a Theme,
    /// Langue affichée (F186), celle de l'écran : les vues demandent leurs
    /// textes aux catalogues dans cette langue (F187).
    pub(crate) lang: Lang,
    pub(crate) intents: &'a Intents,
    pub(crate) inputs: &'a [Entity<TextInput>],
    /// Liste virtualisée du fil des messages, tenue par la racine.
    pub(crate) chat_list: &'a ChatList,
    /// Fichier des journaux, ouvert par « Ouvrir le fichier » de la vue
    /// des journaux (F64, F149) ; le moteur relit le même.
    pub(crate) log_file: &'a Path,
    /// Place de l'image du partage regardé, relevée par la vue d'appel
    /// (F185) et peinte par-dessus par [`viewer::ShareViewer`].
    pub(crate) video_slot: &'a viewer::VideoSlot,
}

impl Ctx<'_> {
    /// Champ de saisie d'un champ du modèle.
    pub(crate) fn input(&self, field: Field, cx: &gpui::App) -> AnyElement {
        self.inputs
            .iter()
            .find(|input| input.read(cx).field() == field)
            .map_or_else(
                || gpui::Empty.into_any_element(),
                |input| input.clone().into_any_element(),
            )
    }
}
