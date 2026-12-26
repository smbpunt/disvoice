//! GIFs animated in the thread (F241, F273). With "Play GIFs
//! automatically" (the default), every GIF near the visible zone plays;
//! without it, only the one under the pointer. Either way, a GIF too large
//! to play in the thread stays still there (the viewer plays it), nothing
//! plays under the viewer or the picker's "GIF" tab, and nothing is
//! fetched without a live session. Each playing GIF is fetched whole and
//! decoded one frame at a time by the interface; once it stops, its bytes
//! wait in the reserve of the thread (`gif_reserve`), to play again without
//! being fetched.

use disvoice_protocol::{Attachment, FileId};

use super::pictures::{drop_whole, plays_in_thread, start_whole};
use super::thread_images::ThreadImages;
use super::viewer::Whole;
use crate::app::command::Command;
use crate::app::interface_prefs::GifAutoplay;
use crate::app::model::AppModel;
use crate::files::display::PictureUse;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Place;

/// What decides whether a GIF of the thread plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThreadGif {
    /// Small enough to play in the thread (F241's size guard).
    pub(crate) fits: bool,
    /// Its message is near the visible zone (drawn by the thread).
    pub(crate) near: bool,
    /// The pointer stayed on it.
    pub(crate) hovered: bool,
}

/// Does this GIF play in the thread now? `blocked`: the viewer or the
/// "GIF" tab is open, or the server is offline.
pub(crate) fn plays_now(setting: GifAutoplay, gif: ThreadGif, blocked: bool) -> bool {
    if blocked || !gif.fits {
        return false;
    }
    match setting {
        GifAutoplay::On => gif.near || gif.hovered,
        GifAutoplay::Off => gif.hovered,
    }
}

impl AppModel {
    /// The pointer stayed on a GIF of the thread. Not told while the
    /// viewer or the "GIF" tab is open: a hover told late (its delay ran
    /// while the viewer opened) would fetch the viewer's file under the
    /// same transfer, and its leave would cancel the viewer's.
    pub(super) fn hover(&mut self, file: FileId) -> Vec<Command> {
        let tab = self.files.gifs.picker_shown();
        let pictures = &mut self.files.pictures;
        if pictures.viewer.is_none() && !tab {
            pictures.hovered = Some(file);
        }
        Vec::new()
    }

    /// The pointer left `file` (a late leave of another GIF changes
    /// nothing).
    pub(super) fn unhover(&mut self, file: FileId) -> Vec<Command> {
        self.files.pictures.hovered.take_if(|at| *at == file);
        Vec::new()
    }

    /// Every GIF of the thread stops (the viewer opens, the "GIF" tab is
    /// shown): their fetches are cancelled before anything else asks for
    /// the same file.
    pub(crate) fn stop_thread_gif(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        if let Some(place) = self.current() {
            self.files.pictures.stop_playing(place, &mut commands);
        }
        commands
    }

    /// After each change: the GIFs that should play start, the others
    /// stop. `images`: those of the loaded messages. `online`: the server of
    /// the thread has a live session.
    pub(super) fn settle_playing(
        &mut self,
        place: Place,
        images: &ThreadImages<'_>,
        online: bool,
        commands: &mut Vec<Command>,
    ) {
        let setting = self.interface.gif_autoplay;
        let tab = self.files.gifs.picker_shown();
        let pictures = &mut self.files.pictures;
        let blocked = !online || tab || pictures.viewer.is_some();
        let hovered = pictures.hovered;
        let near: Vec<FileId> = pictures
            .thumbnails
            .near_files()
            .iter()
            .filter_map(PictureId::file)
            .collect();
        let candidates = near.iter().copied().chain(hovered).collect::<Vec<_>>();
        let mut wanted = Vec::new();
        for file in candidates {
            let Some(attachment) = images.find(file) else {
                continue;
            };
            let gif = ThreadGif {
                fits: plays_in_thread(attachment),
                near: near.contains(&file),
                hovered: hovered == Some(file),
            };
            if plays_now(setting, gif, blocked) && !wanted.iter().any(|(at, _)| *at == file) {
                wanted.push((file, attachment));
            }
        }
        pictures.play(place, wanted, images, commands);
    }
}

impl super::pictures::Pictures {
    /// Only the GIFs `wanted` play: the others stop, those that start come
    /// from the reserve or are fetched. One that left the thread (`images`)
    /// is not kept.
    fn play(
        &mut self,
        place: Place,
        wanted: Vec<(FileId, &Attachment)>,
        images: &ThreadImages<'_>,
        commands: &mut Vec<Command>,
    ) {
        let present = |file| images.find(file).is_some();
        // Out of the reserve before those that stop come in: they could
        // send them away.
        let resumed: Vec<_> = (wanted.iter())
            .filter_map(|(file, _)| Some((*file, Whole::Ready(self.reserve.take(*file)?))))
            .collect();
        let playing = std::mem::take(&mut self.playing);
        let (kept, gone): (Vec<_>, Vec<_>) = playing
            .into_iter()
            .partition(|(file, _)| wanted.iter().any(|(at, _)| at == file));
        self.playing = kept;
        self.playing.extend(resumed);
        for (file, whole) in gone {
            self.stop(place, (file, whole), present(file), commands);
        }
        if !self.reserve.is_empty() {
            self.reserve.retain(present);
        }
        for (file, attachment) in wanted {
            if !self.playing.iter().any(|(at, _)| *at == file) {
                let whole = start_whole(place, attachment, PictureUse::Thumbnail, commands);
                self.playing.push((file, whole));
            }
        }
    }

    /// This GIF stops: its fetch is cancelled, or its bytes go to the
    /// reserve if its message is still in the thread.
    fn stop(
        &mut self,
        place: Place,
        (file, whole): (FileId, Whole),
        present: bool,
        commands: &mut Vec<Command>,
    ) {
        drop_whole(place, file.into(), &whole, commands);
        if let Whole::Ready(bytes) = whole
            && present
        {
            self.reserve.keep(file, bytes);
        }
    }

    /// Every GIF of the thread `place` stops; the pointer is forgotten.
    pub(super) fn stop_playing(&mut self, place: Place, commands: &mut Vec<Command>) {
        self.hovered = None;
        for gif in std::mem::take(&mut self.playing) {
            self.stop(place, gif, true, commands);
        }
    }

    /// The whole bytes of `file` arrived, or not: kept if it still plays.
    pub(super) fn playing_outcome(&mut self, file: FileId, outcome: &Whole) {
        let awaited = self
            .playing
            .iter_mut()
            .find(|(at, whole)| *at == file && *whole == Whole::Loading);
        if let Some((_, whole)) = awaited {
            *whole = outcome.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gif(fits: bool, near: bool, hovered: bool) -> ThreadGif {
        ThreadGif {
            fits,
            near,
            hovered,
        }
    }

    /// F273: with the setting (the default), a GIF near the visible zone
    /// plays by itself; without it, only under the pointer.
    #[test]
    fn gifs_play_by_themselves_unless_the_setting_is_off() {
        assert_eq!(GifAutoplay::default(), GifAutoplay::On);
        assert!(plays_now(GifAutoplay::On, gif(true, true, false), false));
        assert!(!plays_now(GifAutoplay::Off, gif(true, true, false), false));
        assert!(plays_now(GifAutoplay::Off, gif(true, true, true), false));
        assert!(plays_now(GifAutoplay::On, gif(true, false, true), false));
        assert!(!plays_now(GifAutoplay::On, gif(true, false, false), false));
    }

    /// F241: a GIF too large for the thread stays still there, setting or
    /// pointer; nothing plays under the viewer, the "GIF" tab or offline.
    #[test]
    fn the_size_guard_and_the_viewer_stop_every_gif() {
        for setting in [GifAutoplay::On, GifAutoplay::Off] {
            assert!(!plays_now(setting, gif(false, true, true), false));
            assert!(!plays_now(setting, gif(true, true, true), true));
        }
    }
}
