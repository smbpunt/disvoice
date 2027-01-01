//! Views: one render function per part of the screen, which draws what
//! the model computed and passes the clicks along as actions.

pub(crate) mod about;
pub(crate) mod admin;
mod admin_gifs;
pub(crate) mod admin_lists;
pub(crate) mod admin_members;
pub(crate) mod admin_moves;
pub(crate) mod admin_nav;
pub(crate) mod admin_panel;
mod admin_previews;
mod admin_question;
pub(crate) mod admin_roles;
mod admin_see_as;
mod admin_server;
mod admin_settings;
pub(crate) mod admin_storage;
mod admin_theme;
mod admin_video;
pub(crate) mod appearance;
pub(crate) mod attachments;
pub(crate) mod audio_settings;
pub(crate) mod bubble;
mod call;
pub(crate) mod call_bar;
mod call_row;
pub(crate) mod channel_videos;
mod channels;
pub(crate) mod chat;
mod check_list;
mod color_choice;
pub(crate) mod composer;
mod composer_files;
pub(crate) mod controls;
mod direct;
pub(crate) mod emoji_picker;
mod fit;
mod gif_picker;
mod groups;
pub(crate) mod home;
mod home_button;
pub(crate) mod home_calm;
pub(crate) mod home_cards;
pub(crate) mod image_viewer;
pub(crate) mod launcher;
mod link_preview;
mod link_warning;
pub(crate) mod logs;
mod lookup;
pub(crate) mod main_area;
pub(crate) mod member_card;
pub(crate) mod members;
pub(crate) mod message;
pub(crate) mod message_actions;
pub(crate) mod modals;
pub(crate) mod moderation;
mod mosaic;
pub(crate) mod moves;
pub(crate) mod music_card;
mod note;
mod notice;
mod notifications;
mod open_windows;
pub(crate) mod participants;
pub(crate) mod pins;
mod playback;
mod player;
pub(crate) mod player_layer;
mod player_window;
pub(crate) mod player_windows;
mod playing;
pub(crate) mod profile;
pub(crate) mod queue;
pub(crate) mod reactions;
mod replies;
pub(crate) mod rich_text;
mod role_pill;
pub(crate) mod search_results;
mod see_video;
pub(crate) mod select;
mod server_photo;
pub(crate) mod servers;
pub(crate) mod settings;
mod settings_cues;
pub(crate) mod share_window;
pub(crate) mod shortcuts;
pub(crate) mod side_panel;
pub(crate) mod slider;
mod status_menu;
mod system_bar;
#[cfg(test)]
pub(crate) mod tests;
mod theme_notice;
mod theme_preview;
mod themes;
pub(crate) mod thread_text;
mod title_zones;
pub(crate) mod top_bar;
pub(crate) mod user_panel;
pub(crate) mod video;
mod video_bar;
mod video_places;
mod video_tile;
pub(crate) mod viewer;
pub(crate) mod viewer_window;
mod watch_notice;
mod webcam;
pub(crate) mod widgets;
pub(crate) mod window_controls;

use std::path::Path;

use disvoice_client_core::app::Field;
use disvoice_client_core::i18n::Lang;
use gpui::{AnyElement, Entity, IntoElement as _};

use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme::Theme;
pub(crate) use player::PlayerPlace;
pub(crate) use title_zones::TitleZones;
pub(crate) use video_places::VideoPlaces;

/// What the root records of its drawing, for what is drawn after it.
#[derive(Clone, Default)]
pub(crate) struct Places {
    /// Places of the videos (F185, F461), read by the layer above.
    pub(crate) videos: VideoPlaces,
    /// Place of the YouTube player (F532), read by its layer.
    pub(crate) player: PlayerPlace,
    /// Zones of the title bar (F556), told to the window by the shell.
    pub(crate) title: TitleZones,
}

impl Places {
    /// Forgets them all: the root is drawn again.
    pub(crate) fn clear(&self) {
        self.videos.clear();
        self.player.clear();
        self.title.clear();
    }
}

/// What the views need in addition to the screen to draw.
pub(crate) struct Ctx<'a> {
    /// Applied theme (F156): every style value comes from it.
    pub(crate) theme: &'a Theme,
    /// Displayed language (F186), that of the screen: the views ask the
    /// catalogues for their texts in this language (F187).
    pub(crate) lang: Lang,
    pub(crate) intents: &'a Intents,
    pub(crate) inputs: &'a [Entity<TextInput>],
    /// Virtualized list of the message thread, held by the root.
    pub(crate) chat_list: &'a ChatList,
    /// Log file, opened by "Ouvrir le fichier" of the logs
    /// view (F64, F149); the engine rereads the same one.
    pub(crate) log_file: &'a Path,
    /// Places of the videos, recorded by the views that show them (F185,
    /// F461); [`viewer::ShareViewer`] paints them there.
    pub(crate) video_places: &'a VideoPlaces,
    /// Place of the YouTube player in the call view, which records it (F532);
    /// [`player_layer::PlayerLayer`] lays it there.
    pub(crate) player_place: &'a PlayerPlace,
    /// Zones of the title bar, recorded by [`window_controls`] (F556).
    pub(crate) title_zones: &'a TitleZones,
    /// The open list of the dropdowns (F484), owned by the root.
    pub(crate) open_list: &'a select::OpenList,
    /// Picture cache of the window, owned by the root (F240 to F242).
    pub(crate) pictures: &'a Entity<attachments::PictureCache>,
    /// Pictures the thread drew in this draw (F240).
    pub(crate) near: &'a attachments::NearPictures,
    /// Thumbnails of the launcher, owned by the root (F452).
    pub(crate) thumbnails: &'a launcher::Thumbnails,
    /// Scroll of the queue in the right column, owned by the root (F562).
    pub(crate) queue_scroll: &'a queue::QueueScroll,
    /// Moves in the list of the "Canaux" tab, owned by the root (F581).
    pub(crate) list_moves: &'a admin_moves::ListMoves,
    /// Moves in the list of the "Rôles" tab, owned by the root (F595).
    pub(crate) role_moves: &'a admin_roles::moves::RoleMoves,
    /// Backdrop of the window, drawn again in the preview of the theme (F494).
    pub(crate) backdrop: &'a Entity<Backdrop>,
}

/// What draws a view that needs nothing of the main window: the banner and the
/// buttons of the player are in its own windows too (F535).
#[derive(Clone, Copy)]
pub(crate) struct Pen<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) intents: &'a Intents,
}

impl<'a> From<&Ctx<'a>> for Pen<'a> {
    fn from(ctx: &Ctx<'a>) -> Self {
        Self {
            theme: ctx.theme,
            intents: ctx.intents,
        }
    }
}

impl Ctx<'_> {
    /// Input field of a model field.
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
