//! `GET /files/<id>[/thumbnail]` (F232): the right to read the message of
//! the file is read again at each request, then the file goes out in chunks
//! of 64 KiB. `GET /gifs/<id>[/thumbnail]` (F250): a GIF of the library,
//! while the library is enabled, served the same way; `GET /avatars/<id>`
//! (F303, F365): a profile picture while pictures are enabled, or the
//! picture of the server while it is enabled; `GET /previews/<id>` (F428):
//! a picture of a link preview, to the readers of its message;
//! `GET /themes/<id>` (F506): the background image of the current theme of
//! the server, to any session. A watcher
//! cuts the connection when the session closes or when no chunk went out
//! for the idle delay: hyper stops asking for chunks when the client does
//! not read, so the body alone cannot notice either.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{AvatarId, ErrorCode, FileId, GifId, PreviewPictureId, ThemeId};
use futures_util::{Stream, stream};
use http_body_util::{BodyExt, StreamBody};
use hyper::Response;
use hyper::body::{Bytes, Frame};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::{Notify, watch};

use super::access::{Grant, session_closed};
use super::response::{self, Body};
use super::target::Refusal;
use crate::files::{BlobHash, BlobStore, Part, readable_file};
use crate::gifs::{library_state, pick, require_enabled};
use crate::link_preview::readable_preview;
use crate::members::Reader;
use crate::net::Context;
use crate::profile::readable_avatar;
use crate::rights;
use crate::server_info::LayoutStore;
use crate::server_theme::readable_background;
use crate::storage::{SqliteStore, StoreError};

/// Size of a chunk read from the disk (T76).
const CHUNK_BYTES: usize = 64 * 1024;

/// Serves part `part` of file `id` to the session of `grant`; `404` for an
/// unknown file as for a file the session may not read. `cut` closes the
/// connection.
pub(crate) async fn download(
    context: &Context,
    grant: Grant,
    (id, part): (FileId, Part),
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let (user, guest) = (grant.session.key.user, grant.session.viewer.guest);
    let now = context.clock.now();
    let found = context
        .database
        .call(move |store| {
            let viewer = store.viewer_now(user, guest)?;
            readable_file(store, (user, viewer), (id, part), now)
        })
        .await
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)?;
    let Some(hash) = found else {
        return Ok(response::refused(Refusal::NotFound));
    };
    serve(context, grant, hash, cut).await
}

/// Serves part `part` of GIF `id` of the library; `404` for an unknown or
/// removed GIF, for any GIF while the library is disabled (F252), and for who
/// may not browse it now (F250).
pub(crate) async fn gif(
    context: &Context,
    grant: Grant,
    (id, part): (GifId, Part),
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let state = library_state(context)
        .await
        .map_err(|code| std::io::Error::other(format!("{code:?}")))?;
    if require_enabled(state).is_err() || !browses_gifs(context, &grant).await? {
        return Ok(response::refused(Refusal::NotFound));
    }
    let content = match pick(&context.gifs, id).await {
        Ok(content) => content,
        Err(ErrorCode::NotFound) => return Ok(response::refused(Refusal::NotFound)),
        Err(code) => return Err(std::io::Error::other(format!("{code:?}"))),
    };
    let hash = match part {
        Part::File => content.file,
        Part::Thumbnail => content.thumbnail,
    };
    serve(context, grant, hash, cut).await
}

/// May the session of `grant` browse the GIF library now (F250)?
async fn browses_gifs(context: &Context, grant: &Grant) -> Result<bool, std::io::Error> {
    let (user, guest) = (grant.session.key.user, grant.session.viewer.guest);
    let job = move |store: &mut SqliteStore| {
        let viewer = store.viewer_now(user, guest)?;
        let channels = store.channels_now()?;
        let allowed = rights::authorize_gif_browsing(viewer, &channels);
        Ok::<_, StoreError>(allowed.is_ok())
    };
    let allowed = context.database.call(job).await;
    allowed
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)
}

/// Serves picture `id`, of a member or of the server, to any connected
/// session (F303, F365); `404` for an identifier unknown, replaced or
/// removed, for the picture of a member whom the session has no way to know
/// (F602), for the picture of a member while profile pictures are disabled
/// (F312) and for that of the server while it is disabled (F366).
pub(crate) async fn avatar(
    context: &Context,
    grant: Grant,
    id: AvatarId,
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let (user, guest) = (grant.session.key.user, grant.session.viewer.guest);
    let company = grant.session.company.clone();
    let found = context
        .database
        .call(move |store| {
            let reader = Reader {
                user,
                viewer: store.viewer_now(user, guest)?,
                company: &company,
            };
            readable_avatar(store, reader, &id)
        })
        .await
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)?;
    let Some(hash) = found else {
        return Ok(response::refused(Refusal::NotFound));
    };
    serve(context, grant, hash, cut).await
}

/// Serves picture `id` of a link preview (F388) to a session that may read
/// its message now (F428); `404` otherwise, as for an unknown identifier,
/// a deleted message or previews disabled.
pub(crate) async fn preview(
    context: &Context,
    grant: Grant,
    id: PreviewPictureId,
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let (user, guest) = (grant.session.key.user, grant.session.viewer.guest);
    let now = context.clock.now();
    let found = context
        .database
        .call(move |store| {
            let viewer = store.viewer_now(user, guest)?;
            readable_preview(store, (user, viewer), &id, now)
        })
        .await
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)?;
    let Some(hash) = found else {
        return Ok(response::refused(Refusal::NotFound));
    };
    serve(context, grant, hash, cut).await
}

/// Serves the background image of theme `id` to any connected session (F506,
/// F512); `404` for a theme unknown, replaced, removed or without image. A
/// download already started goes to its end: its file is open.
pub(crate) async fn theme(
    context: &Context,
    grant: Grant,
    id: ThemeId,
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let found = context
        .database
        .call(move |store| readable_background(store, id))
        .await
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)?;
    let Some(hash) = found else {
        return Ok(response::refused(Refusal::NotFound));
    };
    serve(context, grant, hash, cut).await
}

/// Sends content `hash` to the session of `grant`, watched for its end and
/// for a client that stops reading.
async fn serve(
    context: &Context,
    grant: Grant,
    hash: BlobHash,
    cut: Arc<Notify>,
) -> Result<Response<Body>, std::io::Error> {
    let (file, length) = match context.files.blobs.open(&hash).await {
        Ok(opened) => opened,
        Err(error) => {
            tracing::error!("file {} unreadable: {error}", hash.as_str());
            return Ok(response::refused(Refusal::NotFound));
        }
    };
    let (progress, watched) = watch::channel(());
    let session = grant.session.closed.clone();
    tokio::spawn(watch_download(
        (watched, session),
        cut,
        context.files.idle_timeout,
    ));
    let body = StreamBody::new(chunks(file, grant, progress));
    Ok(response::file(body.boxed_unsync(), length))
}

/// Chunks of `file`, each one noted in `progress`; the stream holds the
/// transfer slot of `grant` until it ends. The end of the session is seen
/// by the watcher, which cuts the connection.
fn chunks<R>(
    file: R,
    grant: Grant,
    progress: watch::Sender<()>,
) -> impl Stream<Item = std::io::Result<Frame<Bytes>>> + Send + 'static
where
    R: AsyncRead + Send + Unpin + 'static,
{
    stream::unfold(
        (file, grant, progress),
        |(mut file, grant, progress)| async move {
            let mut buffer = vec![0; CHUNK_BYTES];
            match file.read(&mut buffer).await {
                Ok(0) => None,
                Ok(read) => {
                    buffer.truncate(read);
                    progress.send_replace(());
                    Some((
                        Ok(Frame::data(Bytes::from(buffer))),
                        (file, grant, progress),
                    ))
                }
                Err(error) => Some((Err(error), (file, grant, progress))),
            }
        },
    )
}

/// Cuts the connection when the session closes or when no chunk went out
/// for `idle`; stops quietly once the body is over.
async fn watch_download(
    (mut progress, mut session): (watch::Receiver<()>, watch::Receiver<()>),
    cut: Arc<Notify>,
    idle: Duration,
) {
    loop {
        tokio::select! {
            biased;
            changed = progress.changed() => {
                if changed.is_err() {
                    return;
                }
            }
            () = session_closed(&mut session) => break,
            () = tokio::time::sleep(idle) => break,
        }
    }
    cut.notify_one();
}
