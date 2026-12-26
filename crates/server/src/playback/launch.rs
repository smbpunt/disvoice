//! Addition of an entry already resolved to the queue of a voice channel: the
//! right to launch (F541), then the queue and its bounds (F519). What finds
//! the title of a link and limits the launches comes before.

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, PlaybackDuration, PlaybackMedia, PlaybackRequester,
    PreviewTitle, QueuePlace, Role, UserId, VideoId,
};

use super::channels::AddRefusal;
use super::handle::NewEntry;
use crate::auth::login::{RoleLookup, UserRecord};
use crate::moderation::UserDirectory;
use crate::net::{Context, internal};
use crate::rights::playback::{LaunchRefusal, may_launch};
use crate::server_info::{Layout, LayoutStore, SettingsStore};
use crate::storage::StoreError;
use crate::voice::requests::voice_channel;

/// Entry ready to be launched.
#[derive(Debug, Clone)]
pub(crate) struct Launch {
    /// Who asked for it.
    pub(crate) requester: UserId,
    /// Voice channel where they were when they asked: launched only if they
    /// still are there.
    pub(crate) voice_channel: ChannelId,
    /// Text channel where they asked, for the note (F539).
    pub(crate) text_channel: ChannelId,
    /// Music or video.
    pub(crate) media: PlaybackMedia,
    /// What to play.
    pub(crate) video_id: VideoId,
    /// Its title, already cleaned.
    pub(crate) title: PreviewTitle,
    /// Its duration, if it is known: the viewers tell it otherwise.
    pub(crate) duration: Option<PlaybackDuration>,
}

/// Why nothing was launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LaunchError {
    /// No right to launch there, or function switched off (F541, F542).
    #[error(transparent)]
    Refused(#[from] LaunchRefusal),
    /// The requester left the voice channel, or it is gone.
    #[error("the requester is not in the voice channel")]
    NotInChannel,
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

/// Launches an entry; its place in the queue, 0 if nothing was playing.
///
/// What it depends on is read in the turn of the announcements, held until the
/// entry is in the queue: a change of right or of nickname finds it there, or
/// is already read.
pub(crate) async fn launch(context: &Context, launch: Launch) -> Result<QueuePlace, LaunchError> {
    let user = launch.requester;
    let read = async {
        let known = context.database.call(move |store| known(store, user)).await;
        known.map_err(internal)?.map_err(internal)
    };
    let add = async |known| Ok(add(context, launch, known).await);
    let added = context.announcements.in_turn(read, add).await;
    added.map_err(|_| LaunchError::Internal)?
}

async fn add(context: &Context, launch: Launch, known: Known) -> Result<QueuePlace, LaunchError> {
    let channel = launch.voice_channel;
    let place = voice_channel(&known.layout, channel).map_err(|_| LaunchError::NotInChannel)?;
    may_launch(known.role, known.state, place.kind)?;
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
}

fn known<S>(store: &S, user_id: UserId) -> Result<Known, StoreError>
where
    S: UserDirectory + RoleLookup + SettingsStore + LayoutStore,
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
    })
}
