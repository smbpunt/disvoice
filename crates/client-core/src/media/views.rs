//! What one watches, as asked of the server (`set_video_views`), pure logic:
//! the whole list each time, a single request in flight, the last list wins.
//! For now, one share at most, in full version and with its sound, on the
//! first slot.

use disvoice_protocol::{
    ClientMessage, UserId, VideoKind, VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio,
    ViewMark, ViewVersion,
};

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
    /// The wanted list is still to be sent.
    to_send: bool,
    in_flight: Option<InFlight>,
    accepted: VideoViews,
    /// Number of the last view: a new one each time a slot changes video, so
    /// that what the server still sends of the previous one can be told
    /// apart.
    mark: ViewMark,
    number: ListNumber,
}

impl ViewList {
    /// Watches the share of `sharer` and nothing else, or nothing any more.
    pub(crate) fn watch(&mut self, sharer: Option<UserId>) {
        if watched(&self.wanted) == sharer {
            return;
        }
        self.wanted = sharer.map_or_else(VideoViews::default, |sharer| {
            self.mark = self.mark.next();
            // One view: always a valid list.
            VideoViews::new(vec![full_view(sharer, self.mark)]).unwrap_or_default()
        });
        self.to_send = *self.last_sent() != self.wanted;
    }

    /// To be sent again even unchanged: the `screen` session opens again, or
    /// a video of the channel started or stopped (the server forgets the
    /// views of the videos that are not there). Nothing to say again when
    /// nothing is watched.
    pub(crate) fn send_again(&mut self) {
        self.to_send |= !self.wanted.as_slice().is_empty();
    }

    /// List to send now, if any: none while another one waits for its
    /// answer.
    pub(crate) fn next(&mut self) -> Option<(ListNumber, ClientMessage)> {
        if !self.to_send || self.in_flight.is_some() {
            return None;
        }
        self.to_send = false;
        self.number = ListNumber(self.number.0 + 1);
        let views = self.wanted.clone();
        self.in_flight = Some(InFlight {
            number: self.number,
            views: views.clone(),
        });
        let request = VideoRequest::SetVideoViews { views };
        Some((self.number, ClientMessage::Video(request)))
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
        self.answered(number).is_some()
    }

    fn answered(&mut self, number: ListNumber) -> Option<VideoViews> {
        self.in_flight
            .take_if(|sent| sent.number == number)
            .map(|sent| sent.views)
    }

    /// Does the server send what one wants to watch?
    pub(crate) fn is_served(&self) -> bool {
        self.accepted == self.wanted
    }

    /// Share the server sends, as far as we know.
    pub(crate) fn served(&self) -> Option<UserId> {
        watched(&self.accepted)
    }

    /// Goes back to what the server already sends, under the same number:
    /// nothing to send.
    pub(crate) fn resume(&mut self) {
        self.wanted = self.accepted.clone();
        self.to_send = false;
    }

    /// Voice lost: nothing is watched any more, and the answers still to
    /// come say nothing. Returns the empty list if the server may still send
    /// something: it follows the one in flight without waiting, and its own
    /// answer is not awaited.
    pub(crate) fn withdraw(&mut self) -> Option<(ListNumber, ClientMessage)> {
        let sent = [self.last_sent(), &self.accepted];
        let watched = sent.iter().any(|views| !views.as_slice().is_empty());
        *self = Self {
            mark: self.mark,
            number: self.number,
            ..Self::default()
        };
        self.to_send = watched;
        let withdrawn = self.next();
        self.in_flight = None;
        withdrawn
    }

    /// List awaiting its answer, and the share it watches (tests).
    #[cfg(test)]
    pub(crate) fn in_flight(&self) -> Option<(ListNumber, Option<UserId>)> {
        let sent = self.in_flight.as_ref()?;
        Some((sent.number, watched(&sent.views)))
    }

    fn last_sent(&self) -> &VideoViews {
        self.in_flight
            .as_ref()
            .map_or(&self.accepted, |sent| &sent.views)
    }
}

fn watched(views: &VideoViews) -> Option<UserId> {
    views.as_slice().first().map(|view| view.user_id)
}

fn full_view(sharer: UserId, mark: ViewMark) -> VideoView {
    VideoView {
        slot: VideoSlot::FIRST,
        mark,
        user_id: sharer,
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

#[cfg(test)]
mod tests;
