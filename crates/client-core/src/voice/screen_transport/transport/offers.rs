//! Offers of the `screen` session: made when tracks are missing, answered,
//! refused or cancelled, one at a time (rules in [`Negotiation`]).
//!
//! [`Negotiation`]: super::Negotiation

use std::time::Instant;

use str0m::change::SdpAnswer;

use super::Transport;
use crate::voice::VoiceError;
use crate::voice::screen_transport::tracks::line;
use crate::voice::screen_transport::{ScreenOffer, TrackGroup};

impl Transport {
    /// Adds to the wanted tracks; returns an offer if one is missing and
    /// none is pending.
    pub(super) fn want(
        &mut self,
        tracks: &[TrackGroup],
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        let missing = self.negotiation.want(tracks);
        if missing.is_empty() {
            return Ok(None);
        }
        let mut changes = self.rtc.sdp_api();
        let added: Vec<_> = missing
            .into_iter()
            .map(|role| {
                let (kind, direction) = line(role);
                (changes.add_media(kind, direction, None, None, None), role)
            })
            .collect();
        let (offer, pending) = changes
            .apply()
            .ok_or_else(|| VoiceError::Rtc("empty \"screen\" offer".into()))?;
        self.negotiation.offered(&added);
        self.pending = Some(pending);
        Ok(Some(ScreenOffer {
            sdp: offer.to_sdp_string(),
            tracks: self.negotiation.offered_tracks()?,
        }))
    }

    /// Server answer; returns the next offer if tracks remain to
    /// add. An unacceptable answer cancels the offer like a refusal:
    /// the error is returned only if there is no next offer to send.
    pub(super) fn accept_answer(&mut self, sdp: &str) -> Result<Option<ScreenOffer>, VoiceError> {
        let Some(pending) = self.pending.take() else {
            return Err(VoiceError::Sdp("answer without a pending offer".into()));
        };
        let accepted = SdpAnswer::from_sdp_string(sdp)
            .map_err(VoiceError::sdp)
            .and_then(|answer| {
                let api = self.rtc.sdp_api();
                api.accept_answer(pending, answer).map_err(VoiceError::sdp)
            });
        match accepted {
            Ok(()) => {
                let queued = self.negotiation.answered();
                self.publish_sender_state();
                if self
                    .gate
                    .as_mut()
                    .is_some_and(|gate| gate.answered(Instant::now()))
                {
                    self.request_keyframe();
                }
                self.want(&queued)
            }
            Err(error) => {
                tracing::warn!("unacceptable \"screen\" answer: {error}");
                match self.forget_offer()? {
                    Some(next) => Ok(Some(next)),
                    None => Err(error),
                }
            }
        }
    }

    /// The server refused the pending offer; returns the next offer if
    /// tracks were requested since.
    pub(super) fn refuse(&mut self) -> Result<Option<ScreenOffer>, VoiceError> {
        if self.pending.is_none() {
            return Ok(None);
        }
        self.forget_offer()
    }

    /// Cancels the pending offer: dropping it is enough for str0m.
    fn forget_offer(&mut self) -> Result<Option<ScreenOffer>, VoiceError> {
        self.pending = None;
        let queued = self.negotiation.refused();
        self.want(&queued)
    }
}
