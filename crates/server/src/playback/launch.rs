//! Addition of entries already found to the queue of a voice channel: the
//! rights to launch (F541) and to write (F516), then the queue and its bounds
//! (F519). What finds the titles and limits the launches comes before
//! (`launches`, `find`).

use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, PlaybackFailure, PlaybackMedia, PlaybackRequester,
    Timestamp, UserId,
};

use super::channels::AddRefusal;
use super::find::Item;
use super::handle::{Added, Addition, Deck, NewEntry, Playlist};
use super::notes::may_write;
use crate::auth::login::{BanLookup, UserRecord};
use crate::chat::ChannelLookup;
use crate::moderation::UserDirectory;
use crate::net::{Context, internal};
use crate::rights::playback::{LaunchLost, LaunchRefusal, may_launch};
use crate::rights::{Channels, Powers, Viewer};
use crate::roles::{RolesReader, powers_in};
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::StoreError;
use crate::voice::Seat;

/// Where someone asked for a launch.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    /// Voice channel where they were: launched only if they still are there.
    pub(super) voice_channel: ChannelId,
    /// Text channel of the note (F539).
    pub(super) text_channel: ChannelId,
}

/// Entries ready to be launched together.
#[derive(Debug, Clone)]
pub(super) struct Launch {
    /// Who asked for them.
    pub(super) requester: UserId,
    pub(super) place: Place,
    /// Music or video.
    pub(super) media: PlaybackMedia,
    /// At least one, in order.
    pub(super) items: Vec<Item>,
    /// The playlist they come from, if any.
    pub(super) playlist: Option<Playlist>,
}

/// Why nothing was launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum LaunchError {
    /// No right to launch there, or function switched off (F541, F542).
    #[error(transparent)]
    Refused(#[from] LaunchRefusal),
    /// The requester left the voice channel, or it is gone.
    #[error("the requester is not in the voice channel")]
    NotInChannel,
    /// The requester does not write in the text channel, or it is gone (F516).
    #[error("the requester does not write in the text channel")]
    CannotWrite,
    /// The queue, or the share of the requester, is full (F519).
    #[error("playback queue full")]
    QueueFull,
    /// Internal error, already logged.
    #[error("internal error")]
    Internal,
}

impl From<AddRefusal> for LaunchError {
    fn from(refusal: AddRefusal) -> Self {
        match refusal {
            AddRefusal::NotInChannel | AddRefusal::NotAllowed(LaunchLost::NoChannel) => {
                LaunchError::NotInChannel
            }
            AddRefusal::NotAllowed(LaunchLost::Refused(refusal)) => refusal.into(),
            AddRefusal::Full(_) => LaunchError::QueueFull,
        }
    }
}

/// Before the request is acknowledged.
impl From<LaunchError> for ErrorCode {
    fn from(error: LaunchError) -> Self {
        match error {
            LaunchError::Refused(refusal) => refusal.into(),
            LaunchError::CannotWrite => ErrorCode::Forbidden,
            LaunchError::NotInChannel | LaunchError::QueueFull => ErrorCode::InvalidState,
            LaunchError::Internal => ErrorCode::Internal,
        }
    }
}

/// Once what it is has been found out: what was allowed no longer is.
impl From<LaunchError> for PlaybackFailure {
    fn from(error: LaunchError) -> Self {
        match error {
            LaunchError::Refused(_) | LaunchError::NotInChannel | LaunchError::CannotWrite => {
                PlaybackFailure::NoLongerAllowed
            }
            LaunchError::QueueFull => PlaybackFailure::QueueFull,
            // Already logged; for the requester, the video was not found out.
            LaunchError::Internal => PlaybackFailure::YoutubeUnavailable,
        }
    }
}

/// May `user`, in voice at this seat, launch there now, from this text channel?
/// The same rule as [`launch`], where everything is asked again.
pub(super) async fn check(
    context: &Context,
    user: UserId,
    (seat, text_channel): (Seat, ChannelId),
) -> Result<(), LaunchError> {
    let known = read(context, user, text_channel).await;
    let known = known.map_err(|_| LaunchError::Internal)?;
    known.allows(seat)
}

/// Launches entries: those that the queue still takes, at least one. The place
/// of the first is 0 if nothing of its kind was playing.
///
/// The right to write and the nickname are read in the turn of the
/// announcements, held until the entries are in the queue: a change of nickname
/// finds them there, or is already read. The right to launch is judged by the
/// queue as they enter, which knows where the requester is then, as a guest or
/// not (F110).
pub(super) async fn launch(context: &Context, launch: Launch) -> Result<Added, LaunchError> {
    let read = read(context, launch.requester, launch.place.text_channel);
    let add = async |known| Ok(add(context, launch, known).await);
    let added = context.announcements.in_turn(read, add).await;
    added.map_err(|_| LaunchError::Internal)?
}

async fn read(context: &Context, user: UserId, text: ChannelId) -> Result<Known, ErrorCode> {
    let now = context.clock.now();
    let known = context
        .database
        .call(move |store| known(store, (user, text), now))
        .await;
    known.map_err(internal)?.map_err(internal)
}

async fn add(context: &Context, launch: Launch, known: Known) -> Result<Added, LaunchError> {
    known.writes_there()?;
    let deck = Deck {
        channel: launch.place.voice_channel,
        media: launch.media,
    };
    let entry = |item: Item| NewEntry {
        requester: known.requester.clone(),
        deck,
        text_channel: launch.place.text_channel,
        video_id: item.video_id,
        title: item.title,
        length: item.duration,
    };
    let addition = Addition {
        entries: launch.items.into_iter().map(entry).collect(),
        playlist: launch.playlist,
    };
    let added = context.playback.add(addition).await;
    let added = added.map_err(|error| {
        internal(error);
        LaunchError::Internal
    })?;
    Ok(added?)
}

/// `user` has a new nickname, already written: their entries carry it.
/// Read again in the same turn as a launch, so that the last one written wins.
pub(crate) async fn renamed(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let read = async {
        let found = context
            .database
            .call(move |store| store.user_by_id(user))
            .await;
        found.map_err(internal)?.map_err(internal)
    };
    let send = async |found: Option<UserRecord>| match found {
        Some(found) => {
            let told = context.playback.rename(user, found.nickname);
            told.map_err(internal)
        }
        None => Ok(()),
    };
    context.announcements.in_turn(read, send).await
}

/// What the right to launch depends on, read at once.
struct Known {
    requester: PlaybackRequester,
    powers: Powers,
    state: FeatureState,
    channels: Arc<Channels>,
    /// Do they write in the text channel?
    writes: bool,
}

impl Known {
    fn allows(&self, seat: Seat) -> Result<(), LaunchError> {
        let place = self.channels.voice_channel(seat.channel);
        let place = place.map_err(|_| LaunchError::NotInChannel)?;
        let viewer = Viewer {
            powers: self.powers,
            guest: seat.guest.then_some(seat.channel),
        };
        may_launch(viewer, self.state, (seat.channel, place))?;
        self.writes_there()
    }

    fn writes_there(&self) -> Result<(), LaunchError> {
        if self.writes {
            Ok(())
        } else {
            Err(LaunchError::CannotWrite)
        }
    }
}

fn known<S>(
    store: &S,
    (user_id, text_channel): (UserId, ChannelId),
    now: Timestamp,
) -> Result<Known, StoreError>
where
    S: UserDirectory + RolesReader + BanLookup + SettingsStore + LayoutStore + ChannelLookup,
{
    let user = store.user_by_id(user_id)?;
    let user = user.ok_or_else(|| StoreError::Corrupt(format!("user {user_id} vanished")))?;
    Ok(Known {
        requester: PlaybackRequester {
            user_id,
            nickname: user.nickname,
        },
        powers: powers_in(store, user_id)?,
        state: store.server_settings()?.playback.state,
        channels: store.channels_now()?,
        writes: may_write(store, (user_id, text_channel), now)?,
    })
}
