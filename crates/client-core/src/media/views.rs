//! What one watches, as asked of the server (`set_video_views`), pure logic:
//! the whole list each time, a single request in flight, the last list wins.
//!
//! What to watch, in which version and with or without its sound, is said by
//! the caller ([`ViewList::show`]); this module only gives each video its
//! slot and its number, and keeps them as long as the video is watched. The
//! `screen` session is given the same list ([`ViewList::wanted`]): it throws
//! away whatever does not carry these numbers.

use disvoice_protocol::{
    ClientMessage, MAX_VIDEO_VIEWS, UserId, VideoKind, VideoRequest, VideoSlot, VideoView,
    VideoViews, ViewAudio, ViewMark, ViewVersion,
};

/// A video of the channel: the share or the webcam of someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VideoId {
    /// Who sends it.
    pub user: UserId,
    /// Their share or their webcam.
    pub kind: VideoKind,
}

impl VideoId {
    /// Share of `user`.
    pub(crate) fn share(user: UserId) -> Self {
        let kind = VideoKind::Share;
        Self { user, kind }
    }

    /// Webcam of `user`.
    pub(crate) fn webcam(user: UserId) -> Self {
        let kind = VideoKind::Webcam;
        Self { user, kind }
    }

    /// Video of this view.
    pub(crate) fn of(view: &VideoView) -> Self {
        Self {
            user: view.user_id,
            kind: view.kind,
        }
    }
}

/// A video to receive, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WantedVideo {
    pub(crate) video: VideoId,
    /// Paused, its last picture stays and nothing is received of it (F465).
    pub(crate) version: ViewVersion,
    /// Only a share that is not paused has a sound: `On` is `Off` for the
    /// others.
    pub(crate) audio: ViewAudio,
}

/// Number of a list sent: an answer that is no longer awaited is recognised.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ListNumber(u64);

/// List sent, no answer yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InFlight {
    number: ListNumber,
    views: VideoViews,
}

/// Lists of views: the wanted one, the one the server is judging and the last
/// one it accepted.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewList {
    wanted: VideoViews,
    /// To be sent even unchanged.
    again: bool,
    in_flight: Option<InFlight>,
    accepted: VideoViews,
    /// The last list sent, if it was refused, or lost: not sent again as it
    /// is, and what the server really has is no longer certain.
    refused: Option<VideoViews>,
    /// Number of the last view: a new one each time a slot changes video, so
    /// that what the server still sends of the previous one can be told
    /// apart.
    mark: ViewMark,
    number: ListNumber,
}

impl ViewList {
    /// Watches the share of `sharer` in full and with its sound, and nothing
    /// else; or nothing any more (tests).
    #[cfg(test)]
    pub(crate) fn watch(&mut self, sharer: Option<UserId>) {
        let share = sharer.map(|sharer| WantedVideo {
            video: VideoId::share(sharer),
            version: ViewVersion::Full,
            audio: ViewAudio::On,
        });
        self.show(share.as_slice());
    }

    /// Watches these videos and no other. One already watched keeps its slot
    /// and its number, whatever changes of its version or sound: its picture
    /// stays. A new one takes a free slot, under a new number; beyond the
    /// slots there are, or twice the same, it is left out.
    pub(crate) fn show(&mut self, videos: &[WantedVideo]) {
        let mut views: Vec<VideoView> = Vec::with_capacity(videos.len());
        let find = |views: &[VideoView], video| {
            let mut views = views.iter();
            views.find(|view| VideoId::of(view) == video).copied()
        };
        let mut added = Vec::new();
        for wanted in videos {
            if find(&views, wanted.video).is_some() {
                continue;
            }
            match find(self.wanted.as_slice(), wanted.video) {
                Some(held) => views.push(view(wanted, held.slot, held.mark)),
                None => added.push(wanted),
            }
        }
        // Once every slot kept is known.
        for wanted in added {
            let taken = |slot| views.iter().any(|view| view.slot == slot);
            let free = slots(wanted.video.kind).find(|slot| !taken(*slot));
            match free {
                Some(slot) if find(&views, wanted.video).is_none() => {
                    self.mark = self.mark.next();
                    views.push(view(wanted, slot, self.mark));
                }
                Some(_) => {}
                None => tracing::debug!("no slot left for {:?}", wanted.video),
            }
        }
        views.sort_by_key(|view| view.slot.get());
        // One view per slot: never more than the list may hold.
        self.wanted = VideoViews::new(views).unwrap_or_default();
    }

    /// What one wants to receive now, sent or not.
    pub(crate) fn wanted(&self) -> &VideoViews {
        &self.wanted
    }

    /// To be sent again even unchanged: the `screen` session opens again, or
    /// a video of the channel started or stopped (the server forgets the
    /// views of the videos that are not there). Nothing to say again when
    /// nothing is watched.
    pub(crate) fn send_again(&mut self) {
        self.again |= !self.wanted.as_slice().is_empty();
    }

    /// List to send now, if any: none while another one waits for its
    /// answer.
    pub(crate) fn next(&mut self) -> Option<(ListNumber, ClientMessage)> {
        if self.in_flight.is_some() || !self.is_due() {
            return None;
        }
        self.again = false;
        self.refused = None;
        self.number = ListNumber(self.number.0 + 1);
        let views = self.wanted.clone();
        self.in_flight = Some(InFlight {
            number: self.number,
            views: views.clone(),
        });
        let request = VideoRequest::SetVideoViews { views };
        Some((self.number, ClientMessage::Video(request)))
    }

    /// Is the wanted list still to be sent, now or after the answer to the one
    /// in flight?
    pub(crate) fn is_due(&self) -> bool {
        let last = match (&self.in_flight, &self.refused) {
            (Some(sent), _) => &sent.views,
            (None, Some(refused)) => refused,
            (None, None) => &self.accepted,
        };
        self.again || *last != self.wanted
    }

    /// The server accepted this list; `false` if its answer was no longer
    /// awaited.
    pub(crate) fn accepted(&mut self, number: ListNumber) -> bool {
        let Some(views) = self.answered(number) else {
            return false;
        };
        self.accepted = views;
        true
    }

    /// This list was refused, or lost: the server keeps the one it had
    /// accepted. `false` if its answer was no longer awaited.
    pub(crate) fn refused(&mut self, number: ListNumber) -> bool {
        let Some(views) = self.answered(number) else {
            return false;
        };
        self.refused = Some(views);
        true
    }

    fn answered(&mut self, number: ListNumber) -> Option<VideoViews> {
        self.in_flight
            .take_if(|sent| sent.number == number)
            .map(|sent| sent.views)
    }

    /// List the server last accepted.
    pub(crate) fn served(&self) -> &VideoViews {
        &self.accepted
    }

    /// Voice lost: nothing is watched any more, and the answers still to
    /// come say nothing. Returns the empty list if the server may still send
    /// something: it follows the one in flight without waiting, and its own
    /// answer is not awaited.
    pub(crate) fn withdraw(&mut self) -> Option<(ListNumber, ClientMessage)> {
        let sent = self.in_flight.as_ref().map(|sent| &sent.views);
        let lists = [sent, self.refused.as_ref(), Some(&self.accepted)];
        let again = lists
            .into_iter()
            .flatten()
            .any(|views| !views.as_slice().is_empty());
        *self = Self {
            mark: self.mark,
            number: self.number,
            again,
            ..Self::default()
        };
        let withdrawn = self.next();
        self.in_flight = None;
        withdrawn
    }

    /// List awaiting its answer (tests).
    #[cfg(test)]
    pub(crate) fn in_flight(&self) -> Option<(ListNumber, &VideoViews)> {
        let sent = self.in_flight.as_ref()?;
        Some((sent.number, &sent.views))
    }
}

/// Slots that receive this kind of video.
fn slots(kind: VideoKind) -> impl Iterator<Item = VideoSlot> {
    (0..MAX_VIDEO_VIEWS as u64)
        .filter_map(|index| VideoSlot::new(index).ok())
        .filter(move |slot| slot.kind() == kind)
}

fn view(wanted: &WantedVideo, slot: VideoSlot, mark: ViewMark) -> VideoView {
    let audible = match (wanted.video.kind, wanted.version) {
        (VideoKind::Share, ViewVersion::Full | ViewVersion::Light) => wanted.audio,
        (VideoKind::Share, ViewVersion::Paused) | (VideoKind::Webcam, _) => ViewAudio::Off,
    };
    VideoView {
        slot,
        mark,
        user_id: wanted.video.user,
        kind: wanted.video.kind,
        version: wanted.version,
        audio: audible,
    }
}

#[cfg(test)]
mod tests;
