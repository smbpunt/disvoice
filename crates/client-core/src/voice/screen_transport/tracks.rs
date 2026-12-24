//! Tracks of the `screen` session, by role (`docs/PROTOCOL.md`, "Role of the
//! tracks"): those already negotiated and those of the pending offer. They
//! are opened by group, all at once: changing source, sound or version then
//! never renegotiates. A track is never removed: it stays silent when we no
//! longer share or watch.

use disvoice_protocol::{MediaId, OfferedTrack, TrackRole, VideoKind, VideoSlot, VideoVersion};
use str0m::media::{Direction, MediaKind, Mid};

use crate::voice::VoiceError;

/// Tracks opened together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackGroup {
    /// Everything one can send of one's share or webcam: both versions, and
    /// the sound of a share even if it has none for now.
    Sent(VideoKind),
    /// What a slot receives: the picture, and the sound for a share.
    Received(VideoSlot),
}

impl TrackGroup {
    /// Roles of its tracks.
    pub(crate) fn roles(self) -> Vec<TrackRole> {
        match self {
            Self::Sent(kind) => {
                let versions = [VideoVersion::Full, VideoVersion::Light];
                let mut roles: Vec<_> = versions
                    .into_iter()
                    .map(|version| picture_role(kind, version))
                    .collect();
                roles.extend(sound_role(kind));
                roles
            }
            Self::Received(slot) => match slot.kind() {
                VideoKind::Share => vec![TrackRole::View { slot }, TrackRole::ViewAudio { slot }],
                VideoKind::Webcam => vec![TrackRole::View { slot }],
            },
        }
    }
}

/// Track that sends this version of one's video.
pub(crate) fn picture_role(kind: VideoKind, version: VideoVersion) -> TrackRole {
    match (kind, version) {
        (VideoKind::Share, VideoVersion::Full) => TrackRole::ShareFull,
        (VideoKind::Share, VideoVersion::Light) => TrackRole::ShareLight,
        (VideoKind::Webcam, VideoVersion::Full) => TrackRole::WebcamFull,
        (VideoKind::Webcam, VideoVersion::Light) => TrackRole::WebcamLight,
    }
}

/// Track that sends the sound of one's video, if it can have one.
pub(crate) fn sound_role(kind: VideoKind) -> Option<TrackRole> {
    match kind {
        VideoKind::Share => Some(TrackRole::ShareAudio),
        VideoKind::Webcam => None,
    }
}

/// Kind and direction of the line of a role.
pub(crate) fn line(role: TrackRole) -> (MediaKind, Direction) {
    match role {
        TrackRole::ShareFull
        | TrackRole::ShareLight
        | TrackRole::WebcamFull
        | TrackRole::WebcamLight => (MediaKind::Video, Direction::SendOnly),
        TrackRole::ShareAudio => (MediaKind::Audio, Direction::SendOnly),
        TrackRole::View { .. } => (MediaKind::Video, Direction::RecvOnly),
        TrackRole::ViewAudio { .. } => (MediaKind::Audio, Direction::RecvOnly),
    }
}

/// Lines of the session and their roles, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lines(Vec<(Mid, TrackRole)>);

impl Lines {
    /// Line of this role.
    pub(crate) fn mid(&self, role: TrackRole) -> Option<Mid> {
        self.0
            .iter()
            .find(|(_, known)| *known == role)
            .map(|(mid, _)| *mid)
    }

    /// Role of this line.
    pub(crate) fn role(&self, mid: Mid) -> Option<TrackRole> {
        self.0
            .iter()
            .find(|(known, _)| *known == mid)
            .map(|(_, role)| *role)
    }

    /// Roles of these groups that have no line yet, once each.
    fn missing(&self, groups: &[TrackGroup]) -> Vec<TrackRole> {
        let mut missing = Vec::new();
        for role in groups.iter().flat_map(|group| group.roles()) {
            if self.mid(role).is_none() && !missing.contains(&role) {
                missing.push(role);
            }
        }
        missing
    }
}

/// Offer sent, no answer yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingOffer {
    /// Lines negotiated if the answer is accepted.
    lines: Lines,
    /// Groups wanted since: they will go with the next offer.
    queued: Vec<TrackGroup>,
}

/// Negotiation of the session's tracks, pure logic: one offer at a
/// time; an offer refused by the server, or whose answer is
/// unacceptable, is forgotten without blocking the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Negotiation {
    /// Negotiated lines (answer accepted).
    negotiated: Lines,
    pending: Option<PendingOffer>,
}

impl Negotiation {
    /// Roles to offer now for these groups. Nothing while an offer awaits
    /// its answer: they will go with the next one.
    pub(crate) fn want(&mut self, groups: &[TrackGroup]) -> Vec<TrackRole> {
        if let Some(pending) = &mut self.pending {
            pending.queued.extend_from_slice(groups);
            return Vec::new();
        }
        self.negotiated.missing(groups)
    }

    /// The offer that adds these lines goes out.
    pub(crate) fn offered(&mut self, added: &[(Mid, TrackRole)]) {
        let mut lines = self.negotiated.clone();
        lines.0.extend_from_slice(added);
        self.pending = Some(PendingOffer {
            lines,
            queued: Vec::new(),
        });
    }

    /// Role of the lines of the pending offer: those it adds and those
    /// already negotiated, which it repeats.
    pub(crate) fn offered_tracks(&self) -> Result<Vec<OfferedTrack>, VoiceError> {
        let lines = self
            .pending
            .as_ref()
            .map_or(&self.negotiated, |pending| &pending.lines);
        lines
            .0
            .iter()
            .map(|(mid, role)| {
                let mid = MediaId::new(mid.to_string()).map_err(VoiceError::sdp)?;
                Ok(OfferedTrack { mid, role: *role })
            })
            .collect()
    }

    /// Answer accepted: its lines are negotiated. Returns the groups
    /// wanted during the wait, to ask for again through [`Self::want`].
    pub(crate) fn answered(&mut self) -> Vec<TrackGroup> {
        let Some(pending) = self.pending.take() else {
            return Vec::new();
        };
        self.negotiated = pending.lines;
        pending.queued
    }

    /// Offer refused by the server, or unacceptable answer: the lines it
    /// added are forgotten (a new request will make them be offered again).
    /// Returns the groups wanted during the wait, to ask for again through
    /// [`Self::want`].
    pub(crate) fn refused(&mut self) -> Vec<TrackGroup> {
        self.pending
            .take()
            .map_or_else(Vec::new, |pending| pending.queued)
    }

    /// Negotiated lines: only these carry media.
    pub(crate) fn lines(&self) -> &Lines {
        &self.negotiated
    }
}

#[cfg(test)]
mod tests;
