//! Tracks of the `screen` session: those we want and those already
//! negotiated. At most one per kind and direction (`docs/PROTOCOL.md`,
//! "Accepted content"); a track is never removed: it stays silent
//! when we no longer share or watch.

use disvoice_protocol::{MediaId, OfferedTrack, ShareAudio, TrackRole, VideoSlot};
use str0m::media::{Direction, MediaKind, Mid};

use crate::voice::VoiceError;

/// Tracks wanted in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ScreenTracks {
    /// Outgoing share: video, and sound depending on the announcement.
    send: Option<ShareAudio>,
    /// Watched share: a receiving video track and a receiving audio track.
    watch: bool,
}

impl ScreenTracks {
    /// Tracks of a sharer: video, and sound if announced.
    pub(crate) fn sharing(audio: ShareAudio) -> Self {
        Self {
            send: Some(audio),
            watch: false,
        }
    }

    /// Tracks of a viewer.
    pub(crate) fn watching() -> Self {
        Self {
            send: None,
            watch: true,
        }
    }

    /// Union of two sets of tracks.
    pub(crate) fn union(self, other: Self) -> Self {
        let send = match (self.send, other.send) {
            (Some(ShareAudio::WithAudio), _) | (_, Some(ShareAudio::WithAudio)) => {
                Some(ShareAudio::WithAudio)
            }
            (Some(ShareAudio::Silent), _) | (_, Some(ShareAudio::Silent)) => {
                Some(ShareAudio::Silent)
            }
            (None, None) => None,
        };
        Self {
            send,
            watch: self.watch || other.watch,
        }
    }

    fn wants(self) -> [(MediaKind, Direction, bool); 4] {
        [
            (MediaKind::Video, Direction::SendOnly, self.send.is_some()),
            (
                MediaKind::Audio,
                Direction::SendOnly,
                self.send == Some(ShareAudio::WithAudio),
            ),
            (MediaKind::Video, Direction::RecvOnly, self.watch),
            (MediaKind::Audio, Direction::RecvOnly, self.watch),
        ]
    }
}

/// Negotiated tracks (or being negotiated).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Mids {
    pub(crate) video_out: Option<Mid>,
    pub(crate) audio_out: Option<Mid>,
    pub(crate) video_in: Option<Mid>,
    pub(crate) audio_in: Option<Mid>,
}

impl Mids {
    fn slot(&mut self, kind: MediaKind, direction: Direction) -> Option<&mut Option<Mid>> {
        match (kind, direction) {
            (MediaKind::Video, Direction::SendOnly) => Some(&mut self.video_out),
            (MediaKind::Audio, Direction::SendOnly) => Some(&mut self.audio_out),
            (MediaKind::Video, Direction::RecvOnly) => Some(&mut self.video_in),
            (MediaKind::Audio, Direction::RecvOnly) => Some(&mut self.audio_in),
            (_, Direction::SendRecv | Direction::Inactive) => None,
        }
    }

    /// Wanted tracks that do not exist yet.
    fn missing(&self, wanted: ScreenTracks) -> Vec<(MediaKind, Direction)> {
        let mut known = self.clone();
        wanted
            .wants()
            .into_iter()
            .filter(|(kind, direction, wanted)| {
                *wanted
                    && known
                        .slot(*kind, *direction)
                        .is_some_and(|slot| slot.is_none())
            })
            .map(|(kind, direction, _)| (kind, direction))
            .collect()
    }

    /// Records the added track.
    fn assign(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        if let Some(slot) = self.slot(kind, direction) {
            *slot = Some(mid);
        }
    }

    /// Role of each of these lines, all active: a track is never stopped.
    fn roles(&self) -> [(Option<Mid>, TrackRole); 4] {
        let slot = VideoSlot::FIRST;
        [
            (self.video_out, TrackRole::ShareFull),
            (self.audio_out, TrackRole::ShareAudio),
            (self.video_in, TrackRole::View { slot }),
            (self.audio_in, TrackRole::ViewAudio { slot }),
        ]
    }

    /// Tracks that these lines fully cover.
    fn covered(&self) -> ScreenTracks {
        let send = self.video_out.map(|_| {
            if self.audio_out.is_some() {
                ShareAudio::WithAudio
            } else {
                ShareAudio::Silent
            }
        });
        ScreenTracks {
            send,
            watch: self.video_in.is_some() && self.audio_in.is_some(),
        }
    }
}

/// Offer sent, no answer yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingOffer {
    /// Tracks negotiated if the answer is accepted.
    mids: Mids,
    /// Tracks wanted since: they will go with the next offer.
    queued: ScreenTracks,
}

/// Negotiation of the session's tracks, pure logic: one offer at a
/// time; an offer refused by the server, or whose answer is
/// unacceptable, is forgotten without blocking the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Negotiation {
    /// Tracks wanted, offered or to be offered.
    wanted: ScreenTracks,
    /// Negotiated tracks (answer accepted).
    negotiated: Mids,
    pending: Option<PendingOffer>,
}

impl Negotiation {
    /// Adds to the wanted tracks; returns those to offer now. Nothing
    /// while an offer awaits its answer: they will go with the
    /// next one.
    pub(crate) fn want(&mut self, tracks: ScreenTracks) -> Vec<(MediaKind, Direction)> {
        if let Some(pending) = &mut self.pending {
            pending.queued = pending.queued.union(tracks);
            return Vec::new();
        }
        self.wanted = self.wanted.union(tracks);
        self.negotiated.missing(self.wanted)
    }

    /// The offer that adds these tracks goes out.
    pub(crate) fn offered(&mut self, added: &[(MediaKind, Direction, Mid)]) {
        let mut mids = self.negotiated.clone();
        for (kind, direction, mid) in added {
            mids.assign(*kind, *direction, *mid);
        }
        self.pending = Some(PendingOffer {
            mids,
            queued: ScreenTracks::default(),
        });
    }

    /// Role of the lines of the pending offer: those it adds and those
    /// already negotiated, which it repeats.
    pub(crate) fn offered_tracks(&self) -> Result<Vec<OfferedTrack>, VoiceError> {
        let mids = self
            .pending
            .as_ref()
            .map_or(&self.negotiated, |pending| &pending.mids);
        mids.roles()
            .into_iter()
            .filter_map(|(mid, role)| mid.map(|mid| (mid, role)))
            .map(|(mid, role)| {
                let mid = MediaId::new(mid.to_string()).map_err(VoiceError::sdp)?;
                Ok(OfferedTrack { mid, role })
            })
            .collect()
    }

    /// Answer accepted: its tracks are negotiated. Returns the tracks
    /// wanted during the wait, to ask for again through [`Self::want`].
    pub(crate) fn answered(&mut self) -> ScreenTracks {
        let Some(pending) = self.pending.take() else {
            return ScreenTracks::default();
        };
        self.negotiated = pending.mids;
        pending.queued
    }

    /// Offer refused by the server, or unacceptable answer: the tracks
    /// it added are no longer wanted (a new request will
    /// make them be offered again). Returns the tracks wanted during the wait, to
    /// ask for again through [`Self::want`].
    pub(crate) fn refused(&mut self) -> ScreenTracks {
        let queued = self
            .pending
            .take()
            .map_or_else(ScreenTracks::default, |pending| pending.queued);
        self.wanted = self.negotiated.covered();
        queued
    }

    /// Negotiated tracks: only these carry media.
    pub(crate) fn mids(&self) -> &Mids {
        &self.negotiated
    }

    /// Can the outgoing video go out? Only on an established session
    /// and a negotiated track: before that, str0m would silently lose the frame.
    pub(crate) fn can_send_video(&self, connected: bool) -> bool {
        connected && self.negotiated.video_out.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_missing_tracks_are_offered() {
        let mut mids = Mids::default();
        let silent = ScreenTracks::sharing(ShareAudio::Silent);
        assert_eq!(
            mids.missing(silent),
            [(MediaKind::Video, Direction::SendOnly)]
        );
        mids.assign(MediaKind::Video, Direction::SendOnly, Mid::from("0"));
        assert!(mids.missing(silent).is_empty());
        // The sharer starts watching: only the receiving tracks.
        let both = silent.union(ScreenTracks::watching());
        assert_eq!(
            mids.missing(both),
            [
                (MediaKind::Video, Direction::RecvOnly),
                (MediaKind::Audio, Direction::RecvOnly)
            ]
        );
        // Sound wins over silence in the union.
        let loud = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(silent.union(loud), loud);
        assert_eq!(
            mids.missing(loud),
            [(MediaKind::Audio, Direction::SendOnly)]
        );
    }

    fn mid(name: &str) -> Mid {
        Mid::from(name)
    }

    /// Offers the tracks returned by `want`, numbered from `first`.
    fn offer(negotiation: &mut Negotiation, tracks: ScreenTracks, first: u8) -> usize {
        let added: Vec<_> = negotiation
            .want(tracks)
            .into_iter()
            .zip(first..)
            .map(|((kind, direction), index)| (kind, direction, mid(&index.to_string())))
            .collect();
        if !added.is_empty() {
            negotiation.offered(&added);
        }
        added.len()
    }

    #[test]
    fn a_track_wanted_while_an_offer_waits_leaves_with_the_next_one() {
        let mut negotiation = Negotiation::default();
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 0), 2);
        // The share requested during the wait does not go out yet.
        let sharing = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(offer(&mut negotiation, sharing, 2), 0);
        assert!(negotiation.pending.is_some());
        assert!(!negotiation.can_send_video(true));
        // The answer returns it: it goes out in the next offer.
        let queued = negotiation.answered();
        assert_eq!(queued, sharing);
        assert_eq!(negotiation.mids().video_in, Some(mid("0")));
        assert_eq!(offer(&mut negotiation, queued, 2), 2);
        // No outgoing video before the answer, nor before the connection.
        assert!(!negotiation.can_send_video(true));
        negotiation.answered();
        assert!(!negotiation.can_send_video(false));
        assert!(negotiation.can_send_video(true));
        assert_eq!(offer(&mut negotiation, ScreenTracks::default(), 4), 0);
    }

    /// Roles of the pending offer, in the order of the tracks table.
    fn roles(negotiation: &Negotiation) -> Vec<(String, TrackRole)> {
        let tracks = negotiation.offered_tracks().unwrap();
        let roles = tracks.into_iter();
        roles
            .map(|track| (track.mid.as_str().to_owned(), track.role))
            .collect()
    }

    #[test]
    fn an_offer_gives_the_role_of_its_new_and_old_lines() {
        let slot = VideoSlot::FIRST;
        let mut negotiation = Negotiation::default();
        offer(&mut negotiation, ScreenTracks::watching(), 0);
        let received = [
            ("0".to_owned(), TrackRole::View { slot }),
            ("1".to_owned(), TrackRole::ViewAudio { slot }),
        ];
        assert_eq!(roles(&negotiation), received);
        negotiation.answered();
        let sharing = ScreenTracks::sharing(ShareAudio::WithAudio);
        offer(&mut negotiation, sharing, 2);
        let mut all = vec![
            ("2".to_owned(), TrackRole::ShareFull),
            ("3".to_owned(), TrackRole::ShareAudio),
        ];
        all.extend(received.clone());
        assert_eq!(roles(&negotiation), all);
        // Refused, its lines are in no later offer.
        negotiation.refused();
        assert_eq!(roles(&negotiation), received);
    }

    #[test]
    fn a_refused_offer_does_not_block_the_next_one() {
        let mut negotiation = Negotiation::default();
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 0), 2);
        // Refused (the watched share stopped before the offer): nothing
        // is negotiated, nothing waits any more, and the track is no longer wanted.
        assert_eq!(negotiation.refused(), ScreenTracks::default());
        assert!(negotiation.pending.is_none());
        assert_eq!(negotiation.mids(), &Mids::default());
        assert_eq!(offer(&mut negotiation, ScreenTracks::default(), 2), 0);
        // A new viewing starts again from an offer.
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 2), 2);
        negotiation.answered();
        assert!(negotiation.mids().video_in.is_some());
    }

    #[test]
    fn a_refusal_keeps_what_was_negotiated_and_what_was_wanted_since() {
        let mut negotiation = Negotiation::default();
        let silent = ScreenTracks::sharing(ShareAudio::Silent);
        offer(&mut negotiation, silent, 0);
        negotiation.answered();
        // The sharer starts watching; during the wait, they ask for the
        // sound of their share.
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 1), 2);
        let loud = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(offer(&mut negotiation, loud, 3), 0);
        let queued = negotiation.refused();
        assert_eq!(queued, loud);
        assert_eq!(negotiation.mids().video_out, Some(mid("0")));
        assert_eq!(negotiation.mids().video_in, None);
        // Only the sound goes out again; watching will be asked for separately.
        assert_eq!(
            negotiation.want(queued),
            [(MediaKind::Audio, Direction::SendOnly)]
        );
    }
}
