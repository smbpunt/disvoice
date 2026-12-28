//! Trial of a version of `yt-dlp`: the sound of a known video, downloaded to
//! its last byte and taken apart like any other. What the version says of
//! itself is not enough: YouTube breaks the sounds first.

use std::time::Duration;

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::CompanionFailure;
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::extractor::{Extractor, SoundPart};
use crate::webm::Demuxer;
use crate::ytdlp::RunLimits;

/// The witness: "Me at the zoo", 19 seconds, the first video of YouTube. One
/// that disappears stops no update: the version in service fails too then.
pub const WITNESS: &str = "jNQXAC9IVRw";

/// Longest download of the sound of the witness, about 300 KB.
const SOUND: Duration = Duration::from_secs(60);

/// Longest trial, with all its tries.
const TRIAL: Duration = Duration::from_secs(300);

/// Largest sound of the witness, in bytes.
const SOUND_BYTES: u64 = 16 << 20;

/// Bounds of `yt-dlp` during a trial, from those of every day.
pub(super) fn limits(usual: RunLimits) -> RunLimits {
    RunLimits {
        sound: SOUND.min(usual.sound),
        sound_places: 1,
        ..usual
    }
}

/// YouTube refuses this machine (F564): the trial says nothing of the version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Refused;

/// Does `extractor` give the sound of the witness?
pub(super) async fn hears(extractor: &impl Extractor, witness: &VideoId) -> Result<bool, Refused> {
    let (parts, received) = mpsc::channel(4);
    let both = async { tokio::try_join!(extractor.sound(witness, parts), listen(received)) };
    let result = match timeout(TRIAL, both).await {
        Ok(both) => both.map(|_| ()),
        Err(_) => Err(CompanionFailure::YoutubeUnavailable),
    };
    if let Err(reason) = result {
        tracing::warn!("no sound from the witness video: {reason:?}");
    }
    match result {
        Err(CompanionFailure::AddressRefused { .. }) => Err(Refused),
        result => Ok(result.is_ok()),
    }
}

/// Takes the file apart, to its end.
async fn listen(mut parts: mpsc::Receiver<SoundPart>) -> Result<(), CompanionFailure> {
    let unreadable = |_| CompanionFailure::UnsupportedAudio;
    let mut file = None;
    while let Some(part) = parts.recv().await {
        match part {
            SoundPart::Start(_) => file = Some((Demuxer::new(), SOUND_BYTES, 0)),
            SoundPart::Bytes(bytes) => {
                let (demuxer, left, frames) = file.as_mut().ok_or(CompanionFailure::Internal)?;
                *left = left
                    .checked_sub(bytes.len() as u64)
                    .ok_or(CompanionFailure::TooLong)?;
                let mut new = Vec::new();
                demuxer.push(&bytes, &mut new).map_err(unreadable)?;
                *frames += new.len();
            }
        }
    }
    let (demuxer, _, frames) = file.ok_or(CompanionFailure::Internal)?;
    demuxer.finish().map_err(unreadable)?;
    if frames == 0 {
        return Err(CompanionFailure::UnsupportedAudio);
    }
    Ok(())
}
