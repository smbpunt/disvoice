//! The messages of the last published screen, given again as they are when
//! what woke the engine cannot change them: a member who speaks, a key typed
//! in the composer, the microphone level... Rebuilding them costs more than
//! all the rest of a screen in a long thread, and the interface compares
//! them one by one unless they are the same slice.
//!
//! A wake-up keeps them only if [`super::wakes`] or the engine loop says so;
//! any other one draws them again.
//! In tests, the messages given again are always compared with those drawn
//! again (`view::chat`).

use std::sync::Arc;

use disvoice_protocol::{ChannelId, FileId};

use super::super::AppModel;
use super::super::message_menu::MessageMenu;
use super::super::photos::PhotoKey;
use crate::app::command::Command;
use crate::app::model::transfers::viewer::Whole;
use crate::app::states::ServerStates;
use crate::app::view::{AppView, MainView, MessageView};
use crate::servers::ServerId;

/// What a wake-up does to the displayed messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Messages {
    /// It changes none of them.
    Kept,
    /// It may change them: they are drawn again.
    Redrawn,
}

/// Messages of the last published screen, until a wake-up that may change
/// them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Drawn(Option<Last>);

#[derive(Debug, Clone)]
struct Last {
    chat: (ServerId, ChannelId),
    /// Menu open then: typing closes it (F226).
    menu: MessageMenu,
    /// Profile pictures in memory then: the rows drawn may send one away
    /// (F300).
    photos: Vec<PhotoKey>,
    /// GIFs that played then: one may start again late, without a fetch,
    /// at the first wake-up after what stopped it closed (F241).
    gifs: Vec<FileId>,
    messages: Arc<[MessageView]>,
}

impl AppModel {
    /// Screen to publish after the wake-ups since the last one: their
    /// messages are those of the last screen if none may have changed them.
    /// The text of the new or edited ones is parsed just before, once
    /// (F190, F200).
    pub(crate) fn next_view(&mut self, states: &dyn ServerStates) -> AppView {
        if self.drawn_messages().is_some() {
            self.sync_excerpts(states);
        } else {
            self.sync_bodies(states);
        }
        let view = self.view(states);
        self.remember(&view);
        view
    }

    /// The excerpts shown beside the thread follow (F218, F323).
    pub(in super::super) fn sync_excerpts(&mut self, states: &dyn ServerStates) {
        self.sync_pin_excerpts(states);
        self.sync_search_excerpts(states);
        self.sync_direct_excerpts(states);
    }

    /// The engine woke up: `messages` says what that does to the displayed
    /// messages, `commands` what is about to be done, which may change them.
    pub(crate) fn woken(&mut self, messages: Messages, commands: &[Command]) {
        if messages == Messages::Redrawn || !commands.is_empty() {
            self.bodies.drawn = Drawn::default();
        }
    }

    /// The messages of the last screen, if they are still those to draw.
    pub(crate) fn drawn_messages(&self) -> Option<&Arc<[MessageView]>> {
        let last = self.bodies.drawn.0.as_ref()?;
        let same = self.current() == Some(last.chat)
            && self.message_menu == last.menu
            && self.photos_loaded().eq(&last.photos)
            && self.gifs_drawn().eq(last.gifs.iter().copied());
        same.then_some(&last.messages)
    }

    fn remember(&mut self, view: &AppView) {
        let chat = match &view.main {
            MainView::Server(server) => server.chat(),
            MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => {
                None
            }
        };
        self.bodies.drawn = Drawn(self.current().zip(chat).map(|(place, chat)| Last {
            chat: place,
            menu: self.message_menu,
            photos: self.photos_loaded().cloned().collect(),
            gifs: self.gifs_drawn().collect(),
            messages: Arc::clone(&chat.messages),
        }));
    }

    fn photos_loaded(&self) -> impl Iterator<Item = &PhotoKey> {
        self.files.photos.loaded().map(|(key, _)| key)
    }

    /// GIFs of the thread that play, their bytes there.
    fn gifs_drawn(&self) -> impl Iterator<Item = FileId> {
        let playing = self.files.pictures.playing.iter();
        playing
            .filter(|(_, whole)| matches!(whole, Whole::Ready(_)))
            .map(|(file, _)| *file)
    }
}
