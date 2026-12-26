//! Addition of an entry already resolved to the queue of a voice channel: the
//! rights to launch (F541) and to write (F516), then the queue and its bounds
//! (F519). What finds the title of a link and limits the launches comes before
//! (`launches`).

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, PlaybackDuration, PlaybackFailure, PlaybackMedia,
    PlaybackRequester, PreviewTitle, QueuePlace, Role, Timestamp, UserId, VideoId,
};

use super::channels::AddRefusal;
use super::handle::NewEntry;
use super::notes::may_write;
use crate::auth::login::{BanLookup, RoleLookup, UserRecord};
use crate::chat::ChannelLookup;
use crate::moderation::UserDirectory;
use crate::net::{Context, internal};
use crate::rights::playback::{LaunchRefusal, may_launch};
use crate::server_info::{Layout, LayoutStore, SettingsStore};
use crate::storage::StoreError;
use crate::voice::requests::voice_channel;

/// Entry ready to be launched.
#[derive(Debug, Clone)]
pub(super) struct Launch {
    /// Who asked for it.
    pub(super) requester: UserId,
    /// Voice channel where they were when they asked: launched only if they
    /// still are there.
    pub(super) voice_channel: ChannelId,
    /// Text channel where they asked, for the note (F539).
    pub(super) text_channel: ChannelId,
    /// Music or video.
    pub(super) media: PlaybackMedia,
    /// What to play.
    pub(super) video_id: VideoId,
    /// Its title, already cleaned.
    pub(super) title: PreviewTitle,
    /// Its duration, if it is known: the viewers tell it otherwise.
    pub(super) duration: Option<PlaybackDuration>,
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
            AddRefusal::NotInChannel => LaunchError::NotInChannel,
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

/// Once YouTube has answered: what was allowed no longer is.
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

/// May `user` launch in this voice channel now, from this text channel? The
/// same rule as [`launch`], which asks it again. Whether they are in the
/// voice channel is asked elsewhere.
pub(super) async fn check(
    context: &Context,
    user: UserId,
    (voice_channel, text_channel): (ChannelId, ChannelId),
) -> Result<(), LaunchError> {
    let known = read(context, user, text_channel).await;
    let known = known.map_err(|_| LaunchError::Internal)?;
    known.allows(voice_channel)
}

/// Launches an entry; its place in the queue, 0 if nothing was playing.
///
/// What it depends on is read in the turn of the announcements, held until the
/// entry is in the queue: a change of right or of nickname finds it there, or
/// is already read.
pub(super) async fn launch(context: &Context, launch: Launch) -> Result<QueuePlace, LaunchError> {
    let read = read(context, launch.requester, launch.text_channel);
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

async fn add(context: &Context, launch: Launch, known: Known) -> Result<QueuePlace, LaunchError> {
    let channel = launch.voice_channel;
    known.allows(channel)?;
    let entry = NewEntry {
        requester: known.requester,
        channel,
        text_channel: launch.text_channel,
        media: launch.media,
        video_id: launch.video_id,
        title: launch.title,
        length: launch.duration,
    };
    let added = context.playback.add(entry).await;
    let place = added.map_err(|error| {
        internal(error);
        LaunchError::Internal
    })?;
    Ok(place?)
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
    role: Role,
    state: FeatureState,
    layout: Layout,
    /// Do they write in the text channel?
    writes: bool,
}

impl Known {
    fn allows(&self, voice: ChannelId) -> Result<(), LaunchError> {
        let place = voice_channel(&self.layout, voice).map_err(|_| LaunchError::NotInChannel)?;
        may_launch(self.role, self.state, place.kind)?;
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
    S: UserDirectory + RoleLookup + BanLookup + SettingsStore + LayoutStore + ChannelLookup,
{
    let user = store.user_by_id(user_id)?;
    let user = user.ok_or_else(|| StoreError::Corrupt(format!("user {user_id} vanished")))?;
    Ok(Known {
        requester: PlaybackRequester {
            user_id,
            nickname: user.nickname,
        },
        role: store.role_of_key(&user.public_key)?,
        state: store.server_settings()?.playback.state,
        layout: store.layout()?,
        writes: may_write(store, (user_id, text_channel), now)?,
    })
}
