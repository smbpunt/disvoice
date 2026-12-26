//! What each panel draws, taken out of the screen: a panel is drawn again
//! when its part changed, and its view is given nothing else of the screen.
//! A view that needs one more value has to add it here, where it counts in
//! the comparison: it cannot be forgotten.

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppView, CallBarView, CallView, CenterView, ChannelGroup, ChatView, ControlsView,
    DirectSectionView, HomeView, ImageViewerView, LauncherView, LevelMenuView, LibraryView,
    MainView, MembersView, ModalView, Monogram, NicknameNoteView, OfflineView, PhotoKey, PinsView,
    QueueView, SearchView, ServerMenuItem, ServerView, ShareView, SideView, Status, StatusMenuView,
    StorageAlertView, TitleBarView, VideoId, VoiceBarView,
};

/// Top row (F228).
#[derive(PartialEq)]
pub(crate) struct TopBar<'a> {
    pub(crate) title: &'a TitleBarView,
    pub(crate) me: Option<&'a Monogram>,
    pub(crate) my_photo: Option<&'a PhotoKey>,
    pub(crate) my_status: Status,
}

impl<'a> TopBar<'a> {
    pub(crate) fn of(view: &'a AppView) -> Self {
        Self {
            title: &view.title_bar,
            me: view.me.as_ref(),
            my_photo: view.me_photo.as_ref(),
            my_status: view.my_status,
        }
    }
}

/// Lines over the main part: information, changes of nickname (F283),
/// reconnection, storage almost full (F260).
#[derive(PartialEq)]
pub(crate) struct Notices<'a> {
    pub(crate) notice: Option<&'a str>,
    pub(crate) nicknames: &'a [NicknameNoteView],
    pub(crate) reconnecting: Option<&'a str>,
    pub(crate) storage: Option<&'a StorageAlertView>,
}

impl<'a> Notices<'a> {
    /// `None` without anything to say.
    pub(crate) fn of(view: &'a AppView) -> Option<Self> {
        let server = server(view);
        let notices = Self {
            notice: view.notice.as_deref(),
            nicknames: &view.nickname_notes,
            reconnecting: server.and_then(|server| server.banner.as_deref()),
            storage: server.and_then(|server| server.storage_alert.as_ref()),
        };
        let nothing = Self {
            notice: None,
            nicknames: &[],
            reconnecting: None,
            storage: None,
        };
        (notices != nothing).then_some(notices)
    }
}

/// Channels column (F180).
#[derive(PartialEq)]
pub(crate) struct Channels<'a> {
    pub(crate) id: ServerId,
    pub(crate) name: &'a str,
    pub(crate) monogram: &'a Monogram,
    pub(crate) photo: Option<&'a PhotoKey>,
    pub(crate) online: &'a str,
    pub(crate) groups: &'a [ChannelGroup],
    pub(crate) direct: Option<&'a DirectSectionView>,
    pub(crate) menu: Option<&'a [ServerMenuItem]>,
    pub(crate) level_menu: Option<&'a LevelMenuView>,
    pub(crate) invite: Option<&'a str>,
    pub(crate) me: Me<'a>,
}

/// Panel at the bottom of the channels column (F180).
#[derive(PartialEq)]
pub(crate) struct Me<'a> {
    pub(crate) name: &'a str,
    pub(crate) monogram: &'a Monogram,
    pub(crate) photo: Option<&'a PhotoKey>,
    pub(crate) role: &'a str,
    pub(crate) voice: Option<&'a str>,
    pub(crate) status_menu: &'a StatusMenuView,
    /// Microphone and headset, when they are there.
    pub(crate) controls: Option<&'a ControlsView>,
}

impl<'a> Channels<'a> {
    /// `None` outside a synced server.
    pub(crate) fn of(view: &'a AppView) -> Option<Self> {
        let server = server(view)?;
        Some(Self {
            id: server.id,
            name: &server.name,
            monogram: &server.monogram,
            photo: server.photo.as_ref(),
            online: &server.online,
            groups: &server.groups,
            direct: server.direct.as_ref(),
            menu: server.menu.as_deref(),
            level_menu: server.level_menu.as_ref(),
            invite: server.invite.as_deref(),
            me: Me {
                name: &server.me,
                monogram: &server.me_monogram,
                photo: server.me_photo.as_ref(),
                role: &server.role,
                voice: server.my_voice.as_deref(),
                status_menu: &server.status_menu,
                controls: server.mute_in_panel.then_some(&view.controls),
            },
        })
    }
}

/// Centre of the window, under the reminders of the videos watched in a
/// window of their own (F154).
#[derive(PartialEq)]
pub(crate) struct Center<'a> {
    pub(crate) reminders: Vec<Reminder<'a>>,
    pub(crate) shown: Shown<'a>,
}

/// A video watched in its window, and what the reminder says.
#[derive(PartialEq)]
pub(crate) struct Reminder<'a> {
    pub(crate) video: VideoId,
    pub(crate) text: &'a str,
}

#[derive(PartialEq)]
pub(crate) enum Shown<'a> {
    Empty,
    Home(&'a HomeView),
    Servers(&'a LibraryView),
    Offline(&'a OfflineView),
    Call(&'a CallView),
    Chat(&'a ChatView),
    NoChannel,
}

impl<'a> Center<'a> {
    pub(crate) fn of(view: &'a AppView) -> Self {
        let viewers = view.share.viewers.iter();
        let reminders = viewers.filter_map(|viewer| {
            Some(Reminder {
                video: viewer.video,
                text: viewer.reminder.as_deref()?,
            })
        });
        Self {
            reminders: reminders.collect(),
            shown: match &view.main {
                MainView::Empty => Shown::Empty,
                MainView::Home(page) => Shown::Home(page),
                MainView::Servers(library) => Shown::Servers(library),
                MainView::Offline(offline) => Shown::Offline(offline),
                MainView::Server(server) => match &server.center {
                    CenterView::Call(call) => Shown::Call(call),
                    CenterView::Chat(chat) => Shown::Chat(chat),
                    CenterView::NoChannel => Shown::NoChannel,
                },
            },
        }
    }
}

/// Right column of a server (F183).
#[derive(PartialEq)]
pub(crate) enum Side<'a> {
    Members(&'a MembersView),
    Pins(&'a PinsView),
    Search(&'a SearchView),
    Queue(&'a QueueView),
}

impl<'a> Side<'a> {
    /// `None` outside a synced server.
    pub(crate) fn of(view: &'a AppView) -> Option<Self> {
        let server = server(view)?;
        Some(match &server.side {
            SideView::Members => Self::Members(&server.members),
            SideView::Pins(shown) => Self::Pins(shown),
            SideView::Search(shown) => Self::Search(shown),
            SideView::Queue(shown) => Self::Queue(shown),
        })
    }
}

/// Call bar (F166, F182).
#[derive(PartialEq)]
pub(crate) struct CallBar<'a> {
    pub(crate) call: &'a CallBarView,
    pub(crate) voice: &'a VoiceBarView,
    pub(crate) controls: &'a ControlsView,
    pub(crate) share: &'a ShareView,
}

impl<'a> CallBar<'a> {
    /// `None` outside voice.
    pub(crate) fn of(view: &'a AppView) -> Option<Self> {
        Some(Self {
            call: view.call.as_ref()?,
            voice: view.voice.as_ref()?,
            controls: &view.controls,
            share: &view.share,
        })
    }
}

/// What goes over the other panels.
#[derive(PartialEq)]
pub(crate) struct Cover<'a> {
    pub(crate) viewer: Option<&'a ImageViewerView>,
    pub(crate) modal: Option<&'a ModalView>,
    pub(crate) launcher: Option<&'a LauncherView>,
}

impl<'a> Cover<'a> {
    /// `None` with nothing on top: the call view then shows the watched share
    /// image; the same rule ([`AppView::covered`]) removes it from there
    /// (F185).
    pub(crate) fn of(view: &'a AppView) -> Option<Self> {
        view.covered().then(|| Self {
            viewer: view.image_viewer(),
            modal: view.modal.as_ref(),
            launcher: view.launcher.as_ref(),
        })
    }
}

fn server(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => None,
    }
}
