//! What the layer of the videos and the root read of a screen: the tiles to
//! paint, and what covers them.

use super::{
    AppView, CallView, CenterView, ImageViewerView, LauncherView, MainView, MemberView,
    MessageView, ModalView, MosaicView, SideView, TileStage, TileView, ViewerFeed,
};
use crate::app::intent::SettingsTab;

/// Does the root paint something over the main window:
/// blocking window or panel ([`ModalView`]), launcher
/// ([`LauncherView`])? A single rule, for the root
/// ([`AppView::covered`]) and for the share's image, which would go in front
/// (F185).
pub(super) fn covers(modal: Option<&ModalView>, launcher: Option<&LauncherView>) -> bool {
    modal.is_some() || launcher.is_some()
}

/// What keeps Tab for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabGround {
    /// The settings page, on the tabs that have a pencil, a trash or a cross.
    Settings,
    /// The administration page.
    Admin,
    /// The card of a member, alone or over the administration page.
    Card,
    /// A question over the administration page.
    Question,
    /// The dialog of the picture of the server.
    ServerPhoto,
}

impl AppView {
    /// What the information banner says (F559).
    pub fn said(&self) -> Option<&str> {
        self.notice.as_ref().map(|notice| notice.text.as_str())
    }

    /// Can the information banner be read (F559)? Not under what covers the
    /// window; the administration page has it at its top (F575).
    pub(crate) fn notice_in_sight(&self) -> bool {
        let page = matches!(self.modal, Some(ModalView::Admin(_)));
        !self.covered() || (page && self.launcher.is_none())
    }

    /// The information banner takes the place of the title of the call view
    /// while a video is watched there: it never takes room from the player,
    /// which would stop (F532, F559).
    pub fn notice_over_the_call(&self) -> bool {
        self.call_view().is_some_and(CallView::seats_the_player)
    }

    /// The videos watched in the call view on screen (F185, F461). Outside
    /// the call view, none: they continue without their image.
    pub fn mosaic(&self) -> Option<&MosaicView> {
        self.call_view()?.mosaic.as_ref()
    }

    fn call_view(&self) -> Option<&CallView> {
        let MainView::Server(server) = &self.main else {
            return None;
        };
        match &server.center {
            CenterView::Call(call) => Some(call),
            CenterView::Chat(_) | CenterView::NoChannel => None,
        }
    }

    /// Does what the system shows of the windows matter (F465, F467)? Only
    /// with a video that is watched, the YouTube player included (F533), or one
    /// of mine in the call view, even covered.
    pub fn follows_windows(&self) -> bool {
        let own = |tile: &TileView| tile.viewer.feed == ViewerFeed::Own;
        let mine = self.mosaic().is_some_and(|mosaic| mosaic.mine.is_some());
        let call = self.call_view();
        let filmed = call.is_some_and(|call| call.webcams.pictures().any(own));
        // The banner of what plays is drawn once a second, only if seen (F528).
        mine || filmed
            || self.shows_a_banner()
            || self.player.is_some()
            || !self.share.viewers.is_empty()
    }

    /// Is the time of what plays drawn (F528): the bar in the call view, the top
    /// of the queue, or the card of the music (F527)?
    pub fn shows_a_banner(&self) -> bool {
        let in_call = self.call_view().is_some_and(|call| call.video.is_some());
        let floating = matches!(self.modal, Some(ModalView::MusicCard(_)));
        in_call
            || floating
            || match self.side() {
                Some(SideView::Queue(queue)) => queue.banner.is_some() || queue.music.is_some(),
                Some(SideView::Music(_)) => true,
                Some(SideView::Members | SideView::Pins(_) | SideView::Search(_)) | None => false,
            }
    }

    /// Something of the page takes the keyboard by Tab: the videos (F461),
    /// the bar of what plays, its card or its queue (F527, F528), the pencil of a
    /// group, a menu that asks twice, the crosses of the files over the composer
    /// (F572), and nothing is over it.
    pub fn reached_by_tab(&self) -> bool {
        // The card of the music floats over the page without closing it; any
        // other window keeps the keyboard for itself.
        let card = matches!(self.modal, Some(ModalView::MusicCard(_)));
        if card && self.launcher.is_none() {
            return true;
        }
        if self.covered() {
            return false;
        }
        self.mosaic().is_some()
            || self.shows_a_banner()
            || matches!(self.side(), Some(SideView::Queue(_)))
            || self.gestures_in_the_chat()
    }

    /// The displayed place has a pencil, a group I manage (F379), a menu open
    /// on a message or a participant, or files with their cross (F571).
    fn gestures_in_the_chat(&self) -> bool {
        let MainView::Server(server) = &self.main else {
            return false;
        };
        let participant = |member: &MemberView| {
            let menu = member.menu.as_ref();
            menu.is_some_and(|menu| menu.remove.is_some())
        };
        server.members.members.iter().any(participant)
            || server.chat().is_some_and(|chat| {
                let files = &chat.composer.files;
                chat.title.pencil.is_some()
                    || !(files.draft.is_empty() && files.editing.is_empty())
                    || chat.messages.iter().any(MessageView::menu_open)
            })
    }

    /// Does Tab move the keyboard over the page? Also in a server, offline
    /// included, for the house of the top row (F589), over the folders of « Vos
    /// serveurs » (F572), and nothing is over it; or within what
    /// [`AppView::tab_stays_in`] says.
    pub fn tab_moves(&self) -> bool {
        let page = matches!(
            self.main,
            MainView::Server(_) | MainView::Offline(_) | MainView::Servers(_)
        );
        self.reached_by_tab() || (page && !self.covered()) || self.tab_stays_in().is_some()
    }

    /// What Tab walks in the order of the screen without ever leaving it: the
    /// tabs of the settings with trashes or crosses (F572), the administration
    /// page (F575), the card of a member (F587), a question over this page, or
    /// the dialog of the picture of the server.
    pub fn tab_stays_in(&self) -> Option<TabGround> {
        let ground = match &self.modal {
            Some(ModalView::Settings(settings)) if self.tab_walks(settings.tab()) => {
                TabGround::Settings
            }
            Some(ModalView::MemberCard(_)) => TabGround::Card,
            Some(ModalView::Admin(admin)) if admin.question.is_some() => TabGround::Question,
            Some(ModalView::Admin(admin)) if admin.card.is_some() => TabGround::Card,
            Some(ModalView::ServerPhoto(_)) => TabGround::ServerPhoto,
            Some(ModalView::Admin(_)) => TabGround::Admin,
            _ => return None,
        };
        self.launcher.is_none().then_some(ground)
    }

    /// Has this tab something for Tab (F572)? Not while a key is awaited for a
    /// shortcut: Tab may be that key.
    fn tab_walks(&self, tab: SettingsTab) -> bool {
        match tab {
            SettingsTab::Profile | SettingsTab::Appearance => true,
            SettingsTab::Shortcuts => !self.captures_input(),
            SettingsTab::Audio | SettingsTab::Notifications | SettingsTab::About => false,
        }
    }

    fn side(&self) -> Option<&SideView> {
        match &self.main {
            MainView::Server(server) => Some(&server.side),
            MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => {
                None
            }
        }
    }

    /// The tiles to paint: none under what covers the main window, the
    /// pictures would go in front of it (F467).
    pub fn tiles_on_screen(&self) -> Vec<TileView> {
        let tiles = self
            .mosaic()
            .map(|mosaic| mosaic.tiles.iter().chain(&mosaic.mine));
        let webcams = self.call_view().map(|call| call.webcams.pictures());
        let tiles = tiles.into_iter().flatten();
        let tiles = tiles.chain(webcams.into_iter().flatten());
        let tiles = tiles.filter(|tile| tile.stage != TileStage::Covered);
        tiles.cloned().collect()
    }

    /// Something is painted over the main window: blocking window,
    /// panel, launcher or image viewer. The images are then removed
    /// from the call view (F185, F467). The YouTube player, laid in front of
    /// everything, also leaves under any menu that can reach it: the model
    /// decides (`Overlay`), and [`AppView::player`] says so (F533).
    pub fn covered(&self) -> bool {
        covers(self.modal.as_ref(), self.launcher.as_ref()) || self.image_viewer().is_some()
    }

    /// Do ← and → go to the image viewer (F242)? Not while a window or
    /// the launcher is drawn over it: they take the keys first.
    pub fn viewer_takes_keys(&self) -> bool {
        self.image_viewer().is_some() && !covers(self.modal.as_ref(), self.launcher.as_ref())
    }

    /// The image viewer of the displayed chat, if open (F242).
    pub fn image_viewer(&self) -> Option<&ImageViewerView> {
        match &self.main {
            MainView::Server(server) => server.chat()?.viewer.as_ref(),
            MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => {
                None
            }
        }
    }
}
