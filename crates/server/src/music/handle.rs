//! The only music program connected (F545), seen from the rest of the server:
//! its state for the admins (F546), the requests it is asked, and the key that
//! lets it stay. The voice task learns there who to ask the sound of.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::{CompanionFailure, CompanionHealth, CompanionVersion};
use disvoice_protocol::{
    CompanionState, PlaybackResults, PlaybackSearch, PlaylistId, PublicKey, VideoId,
};
use tokio::sync::{mpsc, oneshot, watch};

use super::answer::Description;
use super::listing::Listing;
use super::pending::{Ask, Reply};
use super::sound::{SoundAsk, SoundEvent, SoundInbox, SoundOutlet};
use crate::clock::Timer;
use crate::playback::settings::CompanionKey;

/// Why the music program did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum MusicError {
    /// None is connected, or it left meanwhile.
    #[error("no music program")]
    Absent,
    /// Too many requests in progress.
    #[error("too many requests to the music program")]
    Busy,
    /// No answer in time.
    #[error("no answer of the music program")]
    Late,
    /// It says why it cannot.
    #[error("failure of the music program: {0:?}")]
    Failed(CompanionFailure),
}

/// Is a music program connected?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// None: videos by their link only.
    Absent,
    /// One is, whatever its health.
    Connected,
}

/// Is the program that was connected still there?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum Kept {
    /// Nothing changed.
    Unchanged,
    /// It has just been sent away: its key is no longer the one declared.
    SentAway,
}

/// Why the server ends the connection of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dismissal {
    /// Another one took its place.
    Replaced,
    /// Its key is no longer the one declared.
    KeyWithdrawn,
    /// The server stops.
    Stopping,
}

/// A program that proved its key and told its state.
pub(super) struct Program {
    /// Key it proved.
    pub(super) key: PublicKey,
    pub(super) version: CompanionVersion,
    pub(super) health: CompanionHealth,
    /// Requests, read by its session.
    pub(super) asks: mpsc::Sender<Ask>,
    /// What the voice task asks, read by its session.
    pub(super) sounds: mpsc::UnboundedSender<SoundAsk>,
    /// Ends its session.
    pub(super) dismissal: oneshot::Sender<Dismissal>,
}

/// Number of an accepted connection, never given twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Serial(u64);

/// Was a program already there?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arrival {
    /// No.
    First,
    /// Yes: it has just been told that it is replaced.
    Replaces,
}

/// Why a program did not get the place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoPlace {
    /// Its key is not the one declared, or no longer.
    UnknownKey,
    /// The server stops.
    Stopping,
}

/// The place of the program: one at most.
#[derive(Default)]
struct Place {
    last: u64,
    program: Option<Program>,
    /// The server stops: nobody comes in any more.
    closed: bool,
}

impl Place {
    /// Ends the session of the program, if there is one.
    fn dismiss(&mut self, dismissal: Dismissal) -> Option<()> {
        let program = self.program.take()?;
        // Its session may be ending by itself.
        let _ = program.dismissal.send(dismissal);
        Some(())
    }

    /// Is this connection still the one of the program?
    fn holds(&self, serial: Serial) -> bool {
        self.program.is_some() && self.last == serial.0
    }
}

/// The music program, as the rest of the server knows it. Cheap to clone.
#[derive(Clone)]
pub(crate) struct Music {
    place: Arc<watch::Sender<Place>>,
    outlet: SoundOutlet,
    timer: Arc<dyn Timer>,
    certificate: [u8; 32],
}

impl Music {
    /// No program yet; each will prove its key over this certificate
    /// fingerprint, and has its delays counted by `timer`. The sound of the
    /// pieces comes out of the inbox, for the voice task.
    pub(crate) fn new(certificate: [u8; 32], timer: Arc<dyn Timer>) -> (Self, SoundInbox) {
        let (outlet, inbox) = mpsc::unbounded_channel();
        let music = Self {
            place: Arc::default(),
            outlet,
            timer,
            certificate,
        };
        (music, inbox)
    }

    /// Way of the sound to the voice task.
    pub(super) fn outlet(&self) -> &SoundOutlet {
        &self.outlet
    }

    /// Tells the voice task who to ask from now on. Called with the place
    /// held, so that it learns each change in its turn.
    fn tell_voice(&self, program: Option<&Program>) {
        let sounds = program.map(|program| program.sounds.clone());
        // The voice task ends with the server.
        let _ = self.outlet.send(SoundEvent::Program(sounds));
    }

    /// Fingerprint of the certificate that a program must have seen.
    pub(super) fn certificate(&self) -> &[u8; 32] {
        &self.certificate
    }

    pub(super) fn timer(&self) -> &dyn Timer {
        &*self.timer
    }

    /// Is a program connected now?
    pub(crate) fn presence(&self) -> Presence {
        match self.place.borrow().program {
            Some(_) => Presence::Connected,
            None => Presence::Absent,
        }
    }

    /// What an admin is told of the program (F546), this key being declared.
    pub(crate) fn state(&self, declared: Option<CompanionKey>) -> CompanionState {
        if declared.is_none() {
            return CompanionState::NotConfigured;
        }
        let place = self.place.borrow();
        let Some(program) = &place.program else {
            return CompanionState::Absent;
        };
        let version = program.version.clone();
        match program.health.clone() {
            CompanionHealth::Ready { yt_dlp } => CompanionState::Ready { version, yt_dlp },
            CompanionHealth::Degraded { yt_dlp, reason } => CompanionState::Degraded {
                version,
                yt_dlp,
                reason,
            },
        }
    }

    /// Gives the place to `program`, whoever holds it. Called in the turn of
    /// the announcements, where `declared` was read: a key withdrawn at the
    /// same time is either seen here, or finds the program there.
    pub(super) fn install(
        &self,
        declared: Option<CompanionKey>,
        program: Program,
    ) -> Result<(Serial, Arrival), NoPlace> {
        let mut installed = Err(NoPlace::Stopping);
        self.place.send_modify(|place| {
            if place.closed {
                return;
            }
            if declared.map(CompanionKey::get) != Some(program.key) {
                installed = Err(NoPlace::UnknownKey);
                return;
            }
            let arrival = match place.dismiss(Dismissal::Replaced) {
                Some(()) => Arrival::Replaces,
                None => Arrival::First,
            };
            place.last += 1;
            self.tell_voice(Some(&program));
            place.program = Some(program);
            installed = Ok((Serial(place.last), arrival));
        });
        installed
    }

    /// Sends the program away unless its key is still the one `declared`,
    /// read in the turn of the announcements.
    pub(crate) fn keep_only(&self, declared: Option<CompanionKey>) -> Kept {
        let mut kept = Kept::Unchanged;
        self.place.send_if_modified(|place| {
            let key = place.program.as_ref().map(|program| program.key);
            if key.is_none() || key == declared.map(CompanionKey::get) {
                return false;
            }
            kept = Kept::SentAway;
            self.tell_voice(None);
            place.dismiss(Dismissal::KeyWithdrawn).is_some()
        });
        kept
    }

    /// The program of this connection has a new state; `false` if it is the
    /// same, or if another one took its place.
    pub(super) fn set_health(&self, serial: Serial, health: CompanionHealth) -> bool {
        self.place.send_if_modified(|place| {
            if !place.holds(serial) {
                return false;
            }
            let program = place.program.as_mut();
            program.is_some_and(|program| {
                std::mem::replace(&mut program.health, health) != program.health
            })
        })
    }

    /// This connection is over; `false` if the place was not its own any more.
    pub(super) fn left(&self, serial: Serial) -> bool {
        self.place.send_if_modified(|place| {
            let held = place.holds(serial);
            if held {
                self.tell_voice(None);
                place.program = None;
            }
            held
        })
    }

    /// The server stops: the program is disconnected, and none comes in.
    pub(crate) fn stop(&self) {
        self.place.send_modify(|place| {
            place.closed = true;
            place.dismiss(Dismissal::Stopping);
        });
    }

    /// Title and duration of a video.
    pub(crate) async fn describe(&self, video: VideoId) -> Result<Description, MusicError> {
        self.ask(|reply| Ask::Describe(video, reply)).await
    }

    /// Same, for someone who does without after `limit`: `Late` then.
    pub(crate) async fn describe_within(
        &self,
        video: VideoId,
        limit: Duration,
    ) -> Result<Description, MusicError> {
        let deadline = self.timer.elapsed() + limit;
        tokio::select! {
            described = self.describe(video) => described,
            () = self.timer.reach(deadline) => Err(MusicError::Late),
        }
    }

    /// First results of a search (F517).
    pub(crate) async fn search(&self, text: PlaybackSearch) -> Result<PlaybackResults, MusicError> {
        self.ask(|reply| Ask::Search(text, reply)).await
    }

    /// First videos of a playlist (F519).
    pub(crate) async fn list(&self, playlist: PlaylistId) -> Result<Listing, MusicError> {
        self.ask(|reply| Ask::List(playlist, reply)).await
    }

    async fn ask<T>(&self, ask: impl FnOnce(Reply<T>) -> Ask) -> Result<T, MusicError> {
        let asks = {
            let place = self.place.borrow();
            let program = place.program.as_ref().ok_or(MusicError::Absent)?;
            program.asks.clone()
        };
        let (reply, answer) = oneshot::channel();
        // Either end is dropped with the session.
        let sent = asks.send(ask(reply)).await;
        sent.map_err(|_| MusicError::Absent)?;
        answer.await.map_err(|_| MusicError::Absent)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualTimer;

    /// The first public key of RFC 8032.
    fn key() -> PublicKey {
        let hex = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let mut bytes = [0; 32];
        hex::decode_to_slice(hex, &mut bytes).unwrap();
        PublicKey::from_bytes(bytes)
    }

    fn program() -> (Program, oneshot::Receiver<Dismissal>) {
        let (dismissal, dismissed) = oneshot::channel();
        let version = CompanionVersion::new("1.0").unwrap();
        let program = Program {
            key: key(),
            version: version.clone(),
            health: CompanionHealth::Ready { yt_dlp: version },
            asks: mpsc::channel(1).0,
            sounds: mpsc::unbounded_channel().0,
            dismissal,
        };
        (program, dismissed)
    }

    /// F545: a key withdrawn while the program comes in is told as such; a
    /// server that stops is not, or the program would wait as if its key were
    /// wrong.
    #[test]
    fn the_place_is_refused_for_what_it_is() {
        let (music, mut heard) = Music::new([0; 32], Arc::new(ManualTimer::default()));
        let mut told = || match heard.try_recv() {
            Ok(SoundEvent::Program(program)) => Some(program.is_some()),
            Ok(SoundEvent::Stream(..)) | Err(_) => None,
        };
        let declared = CompanionKey::new(key()).ok();
        let withdrawn = music.install(None, program().0);
        assert_eq!(withdrawn, Err(NoPlace::UnknownKey));
        let (one, mut dismissed) = program();
        let (first, arrival) = music.install(declared, one).unwrap();
        assert_eq!(arrival, Arrival::First);
        assert_eq!((told(), told()), (Some(true), None), "to the voice task");
        let (_, arrival) = music.install(declared, program().0).unwrap();
        assert_eq!(arrival, Arrival::Replaces);
        assert_eq!(dismissed.try_recv(), Ok(Dismissal::Replaced));
        assert!(!music.left(first), "the place is no longer its own");
        assert_eq!((told(), told()), (Some(true), None), "only the new one");
        assert_eq!(music.presence(), Presence::Connected);
        music.stop();
        let stopping = music.install(declared, program().0);
        assert_eq!(stopping, Err(NoPlace::Stopping));
        assert_eq!(music.presence(), Presence::Absent);
    }
}
