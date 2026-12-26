//! Pictures of the shown GIFs: fixed thumbnails (`GET /gifs/<id>/thumbnail`)
//! for the GIFs the list draws (its visible rows, or its first screen until
//! it drew one), and the whole GIF under the pointer (`GET /gifs/<id>`),
//! one at a time, dropped when the pointer leaves, when it is scrolled
//! away or when the list is no longer shown. Only the thumbnails near the
//! visible zone are fetched, however many pages were loaded; those already
//! there stay until the tab closes, another search included, within a
//! budget: those drawn longest ago leave first, never one drawn now.
//! Everything
//! goes through the transfers of the engine (4 at once per server, the
//! same line as the files). A thumbnail that failed is not asked again
//! before the server's next session.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use disvoice_protocol::{GifId, GifItem};

use super::Browse;
use crate::app::command::Command;
use crate::app::model::AppModel;
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::{FetchPart, MAX_SHOWN_BYTES};
use crate::app::model::transfers::viewer::Whole;
use crate::files::budget::leaving;
use crate::files::display::PictureUse;
use crate::servers::ServerId;

/// Thumbnails asked while the list has drawn nothing yet: its first
/// screen, one page.
const FIRST_SCREEN: usize = disvoice_protocol::GIF_PAGE_SIZE;

/// Bytes of thumbnails kept, those drawn now included.
const BUDGET: usize = 8 * 1024 * 1024;

/// A picture of a GIF to fetch into memory, for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GifFetchOrder {
    pub(crate) server: ServerId,
    pub(crate) gif: GifId,
    pub(crate) part: FetchPart,
    /// Exact size of the whole GIF; unused for a thumbnail.
    pub(crate) size: u64,
}

/// A thumbnail kept.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Thumb {
    Asked,
    /// Its bytes, and when the list last drew it.
    Ready {
        bytes: Arc<[u8]>,
        seen: u64,
    },
}

/// Where the thumbnail of a GIF stands, for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThumbState<'a> {
    Waiting,
    Ready(&'a Arc<[u8]>),
    Failed,
}

/// Pictures of the shown list.
#[derive(Debug, Clone, Default)]
pub(crate) struct GifPictures {
    server: Option<ServerId>,
    /// Asked or in memory, by the text of the opaque identifier.
    thumbnails: HashMap<String, (GifId, Thumb)>,
    /// Thumbnails that failed, per server, until its next session.
    failed: HashMap<ServerId, HashSet<String>>,
    clock: u64,
    /// The GIF playing under the pointer.
    pub(crate) hovered: Option<(GifId, Whole)>,
}

impl GifPictures {
    /// Thumbnail of a GIF of the list.
    pub(crate) fn thumbnail(&self, server: ServerId, gif: &GifId) -> ThumbState<'_> {
        let failed = self
            .failed
            .get(&server)
            .is_some_and(|failed| failed.contains(gif.as_str()));
        match self.thumbnails.get(gif.as_str()) {
            Some((_, Thumb::Ready { bytes, .. })) => ThumbState::Ready(bytes),
            Some((_, Thumb::Asked)) => ThumbState::Waiting,
            None if failed => ThumbState::Failed,
            None => ThumbState::Waiting,
        }
    }

    /// The bytes of the GIF playing, if `gif` plays.
    pub(crate) fn playing(&self, gif: &GifId) -> Option<&Arc<[u8]>> {
        match &self.hovered {
            Some((at, Whole::Ready(bytes))) if at == gif => Some(bytes),
            Some(_) | None => None,
        }
    }

    /// Thumbnails asked or in memory.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.thumbnails.len()
    }

    /// Bytes of the thumbnails in memory.
    pub(crate) fn kept_bytes(&self) -> usize {
        let weight = |(_, thumb): &(GifId, Thumb)| match thumb {
            Thumb::Asked => 0,
            Thumb::Ready { bytes, .. } => bytes.len(),
        };
        self.thumbnails.values().map(weight).sum()
    }

    /// The thumbnails of the GIFs near the visible zone (`near`, or the
    /// first screen while it is empty) are fetched; the fetches of the
    /// others are cancelled. The GIF playing stops once it is no longer
    /// drawn.
    pub(super) fn settle(&mut self, browse: Option<&Browse>, near: &[GifId]) -> Vec<Command> {
        let Some(browse) = browse else {
            return Vec::new();
        };
        let server = browse.server;
        self.server = Some(server);
        let wanted: Vec<&GifItem> = if near.is_empty() {
            browse.items.iter().take(FIRST_SCREEN).collect()
        } else {
            browse
                .items
                .iter()
                .filter(|item| near.contains(&item.id))
                .collect()
        };
        let mut commands = self.draw(server, &wanted);
        let failed = self.failed.get(&server);
        for item in wanted {
            let known = self.thumbnails.contains_key(item.id.as_str())
                || failed.is_some_and(|failed| failed.contains(item.id.as_str()));
            if !known {
                let entry = (item.id.clone(), Thumb::Asked);
                self.thumbnails.insert(item.id.as_str().to_owned(), entry);
                commands.push(fetch(server, item.id.clone(), FetchPart::Thumbnail, 0));
            }
        }
        if !near.is_empty()
            && self
                .hovered
                .as_ref()
                .is_some_and(|(gif, _)| !near.contains(gif))
        {
            self.stop(&mut commands);
        }
        commands
    }

    /// The list draws `wanted`: the thumbnails of the others stop being
    /// fetched, and stay within the budget if they arrived.
    fn draw(&mut self, server: ServerId, wanted: &[&GifItem]) -> Vec<Command> {
        let wanted: HashSet<&str> = wanted.iter().map(|item| item.id.as_str()).collect();
        self.clock += 1;
        let clock = self.clock;
        let mut commands = Vec::new();
        self.thumbnails.retain(|id, (gif, thumb)| {
            let drawn = wanted.contains(id.as_str());
            match thumb {
                Thumb::Ready { seen, .. } if drawn => *seen = clock,
                Thumb::Asked if !drawn => {
                    commands.push(cancel(server, gif.clone(), FetchPart::Thumbnail));
                    return false;
                }
                Thumb::Ready { .. } | Thumb::Asked => {}
            }
            true
        });
        self.trim();
        commands
    }

    /// Beyond the budget, the thumbnails drawn longest ago leave, never
    /// those drawn now.
    fn trim(&mut self) {
        let spare = (self.thumbnails.iter())
            .filter_map(|(id, (_, thumb))| match thumb {
                Thumb::Ready { bytes, seen } if *seen < self.clock => {
                    Some((*seen, id.clone(), bytes.len()))
                }
                Thumb::Ready { .. } | Thumb::Asked => None,
            })
            .collect();
        for id in leaving(spare, self.kept_bytes(), BUDGET) {
            self.thumbnails.remove(&id);
        }
    }

    /// Another search in the same tab: nothing of the former list is
    /// fetched nor plays any more; the thumbnails already there stay.
    pub(super) fn list_changed(&mut self) -> Vec<Command> {
        let Some(server) = self.server else {
            return Vec::new();
        };
        let mut commands = self.draw(server, &[]);
        self.stop(&mut commands);
        commands
    }

    /// The list is no longer shown: its pictures leave memory, the
    /// fetches still on their way are cancelled.
    pub(super) fn release(&mut self) -> Vec<Command> {
        let Some(server) = self.server.take() else {
            return Vec::new();
        };
        let mut commands: Vec<Command> = self
            .thumbnails
            .drain()
            .filter(|(_, (_, thumb))| *thumb == Thumb::Asked)
            .map(|(_, (gif, _))| cancel(server, gif, FetchPart::Thumbnail))
            .collect();
        if let Some((gif, Whole::Loading)) = self.hovered.take() {
            commands.push(cancel(server, gif, FetchPart::Whole));
        }
        commands
    }

    /// Servers whose session ended: their failed thumbnails may be asked
    /// again in the next one.
    pub(super) fn sessions(&mut self, online: impl Fn(ServerId) -> bool) {
        self.failed.retain(|server, _| online(*server));
    }

    /// The pointer leaves the GIF playing: it stops.
    fn stop(&mut self, commands: &mut Vec<Command>) {
        if let Some((gif, whole)) = self.hovered.take()
            && whole == Whole::Loading
            && let Some(server) = self.server
        {
            commands.push(cancel(server, gif, FetchPart::Whole));
        }
    }

    /// The bytes of a picture arrived, or not.
    fn outcome(&mut self, server: ServerId, gif: &GifId, part: FetchPart, got: Whole) {
        if self.server != Some(server) {
            return;
        }
        match part {
            FetchPart::Thumbnail => {
                let Some((_, thumb)) = self.thumbnails.get_mut(gif.as_str()) else {
                    return;
                };
                match got {
                    Whole::Ready(bytes) => {
                        let seen = self.clock;
                        *thumb = Thumb::Ready { bytes, seen };
                        self.trim();
                    }
                    Whole::Loading | Whole::Failed | Whole::TooLarge => {
                        self.thumbnails.remove(gif.as_str());
                        let failed = self.failed.entry(server).or_default();
                        failed.insert(gif.as_str().to_owned());
                    }
                }
            }
            FetchPart::Whole => {
                if let Some((at, whole)) = self.hovered.as_mut()
                    && at == gif
                    && *whole == Whole::Loading
                {
                    *whole = got;
                }
            }
        }
    }
}

/// Does this GIF play under the pointer, by its announced sides and size?
/// The one rule, for the model and the screen.
pub(crate) fn plays(item: &GifItem) -> bool {
    PictureUse::Thumbnail.plays(item.width.get(), item.height.get())
        && item.size.get() <= MAX_SHOWN_BYTES
}

fn fetch(server: ServerId, gif: GifId, part: FetchPart, size: u64) -> Command {
    Command::FetchGif(Box::new(GifFetchOrder {
        server,
        gif,
        part,
        size,
    }))
}

fn cancel(server: ServerId, gif: GifId, part: FetchPart) -> Command {
    Command::CancelGifFetch { server, gif, part }
}

impl AppModel {
    /// The pointer stayed on a GIF of the picker: only it plays (the GIF of
    /// the thread stops), its bytes dropped when the pointer leaves. A GIF
    /// too large stays still.
    pub(super) fn hover_gif(&mut self, gif: Option<GifId>) -> Vec<Command> {
        let pictures = &mut self.files.gifs.pictures;
        if pictures.hovered.as_ref().map(|(at, _)| at) == gif.as_ref() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        pictures.stop(&mut commands);
        let gifs = &mut self.files.gifs;
        let Some(browse) = gifs.browse.as_ref() else {
            return commands;
        };
        let item = gif.and_then(|gif| browse.items.iter().find(|item| item.id == gif));
        if let Some(item) = item.filter(|item| plays(item)) {
            let id = item.id.clone();
            commands.push(fetch(
                browse.server,
                id.clone(),
                FetchPart::Whole,
                item.size.get(),
            ));
            gifs.pictures.server = Some(browse.server);
            gifs.pictures.hovered = Some((id, Whole::Loading));
            commands.extend(self.stop_thread_gif());
        }
        commands
    }

    /// The pointer left `gif`: if it is the one playing, it stops.
    pub(super) fn unhover_gif(&mut self, gif: &GifId) -> Vec<Command> {
        let playing = self.files.gifs.pictures.hovered.as_ref();
        if playing.is_some_and(|(at, _)| at == gif) {
            return self.hover_gif(None);
        }
        Vec::new()
    }

    /// A picture of a GIF arrived, or not.
    pub(crate) fn gif_fetched(&mut self, event: TransferEvent) -> Vec<Command> {
        let pictures = &mut self.files.gifs.pictures;
        match event {
            TransferEvent::GifFetched {
                server,
                gif,
                part,
                bytes,
            } => pictures.outcome(server, &gif, part, Whole::Ready(bytes)),
            TransferEvent::GifFetchFailed { server, gif, part } => {
                pictures.outcome(server, &gif, part, Whole::Failed);
            }
            TransferEvent::Begun { .. }
            | TransferEvent::Sent { .. }
            | TransferEvent::UploadFailed { .. }
            | TransferEvent::Downloaded { .. }
            | TransferEvent::DownloadFailed { .. }
            | TransferEvent::Fetched { .. }
            | TransferEvent::FetchFailed { .. }
            | TransferEvent::PhotoFetched { .. }
            | TransferEvent::PhotoFetchFailed { .. }
            | TransferEvent::ThemeImage { .. } => {}
        }
        Vec::new()
    }
}
