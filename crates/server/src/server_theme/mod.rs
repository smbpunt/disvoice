//! Theme of the server (F506, F507, F512): an admin gives the server a theme
//! (`set_server_theme`), its values in the request and its background image
//! as a received upload of target `theme_background`, or removes it
//! (`remove_server_theme`); every session hears of the change
//! (`server_theme_changed`), then asks for the values (`fetch_server_theme`)
//! and downloads the image (`GET /themes/<id>`).
//!
//! A theme is replaced in one transaction, once everything is checked
//! (`check`): refused at any step, the previous one stays, with its image.
//! The previous image leaves the disk after that, with its last reference.
//! The announcements wait for their turn (`tell`): the snapshot carries the
//! theme too.

mod check;
mod store;
mod tell;

use disvoice_protocol::{
    ErrorCode, MAX_THEME_BACKGROUND_BYTES, RequestId, Role, ThemeId, ThemeRequest, ThemeValues,
    UploadId,
};
use tokio::io::AsyncReadExt;

pub(crate) use store::{
    ServerThemeReader, ServerThemeWriter, StoredBackground, StoredTheme, background_bytes,
    readable_background,
};

use crate::files::{self, BlobStore};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::authorize_server_theme;
use check::{AnnouncedImage, CheckedImage, CheckedValues, Image, check_image, check_values};
use tell::Teller;

/// Handles a request about the theme of the server. Exhaustive and without
/// wildcard: a new request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: ThemeRequest,
) -> Result<(), ErrorCode> {
    match request {
        ThemeRequest::SetServerTheme { values, background } => {
            set(context, caller, values, background).await
        }
        ThemeRequest::RemoveServerTheme => remove(context, caller).await,
        ThemeRequest::FetchServerTheme => {
            let teller = Teller::of(context);
            teller.answer(caller.user_id, request_id).await
        }
    }
}

/// Role of the caller in the registry, where a demotion counts at once; the
/// session learns it only when reading its queue. Someone who is no longer
/// there (banned, kicked, gone) may not change anything any more.
async fn registered_role(context: &Context, caller: Caller) -> Result<Role, ErrorCode> {
    let session = context.hub.session_of(caller.user_id).await;
    let session = session.map_err(internal)?.ok_or(ErrorCode::Forbidden)?;
    Ok(session.user.role)
}

/// `set_server_theme`: the theme of the server becomes this one. Refusals in
/// the order of the protocol: the role, the values, the upload, its image,
/// the total quota.
async fn set(
    context: &Context,
    caller: Caller,
    values: ThemeValues,
    background: Option<UploadId>,
) -> Result<(), ErrorCode> {
    authorize_server_theme(registered_role(context, caller).await?)?;
    let image = background.map_or(Image::Absent, |_| Image::Given);
    let values = read_values(values, image).await?;
    let image = match background {
        Some(upload) => Some(read_image(context, caller, upload).await?),
        None => None,
    };
    // Again: the admin may have been demoted while the image was read.
    let role = registered_role(context, caller).await?;
    let requester = (caller.session(), role, context.clock.now());
    let given = context
        .database
        .call(move |db| store::put(db, requester, &values, image.as_ref()))
        .await
        .map_err(internal)??;
    tracing::info!("user {} changed the theme of the server", caller.user_id);
    changed(context, Some(given)).await
}

/// `remove_server_theme`: the server has no theme any more.
async fn remove(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    let role = registered_role(context, caller).await?;
    context
        .database
        .call(move |db| store::remove(db, role))
        .await
        .map_err(internal)??;
    tracing::info!("user {} removed the theme of the server", caller.user_id);
    changed(context, None).await
}

/// Checks the values on a blocking thread.
async fn read_values(values: ThemeValues, image: Image) -> Result<CheckedValues, ErrorCode> {
    let checked = tokio::task::spawn_blocking(move || check_values(values, image));
    Ok(checked.await.map_err(internal)??)
}

/// Reads the image received by `upload` and checks its header. An upload
/// whose file is not the image announced is erased.
async fn read_image(
    context: &Context,
    caller: Caller,
    upload: UploadId,
) -> Result<CheckedImage, ErrorCode> {
    let requester = (caller.session(), context.clock.now());
    let announced = context
        .database
        .call(move |db| store::announced_image(db, requester, upload))
        .await
        .map_err(internal)??;
    let bytes = read_content(context, &announced).await?;
    let checked = tokio::task::spawn_blocking(move || check_image(announced, &bytes));
    // A decoder that panics on a header has read no image.
    let checked = checked.await.unwrap_or_else(|error| {
        tracing::warn!("header of a background image not read: {error}");
        None
    });
    let Some(image) = checked else {
        files::cancel(context, caller.session(), upload).await?;
        return Err(ErrorCode::NotAnImage);
    };
    Ok(image)
}

/// The bytes of the image, 1 MiB at most.
async fn read_content(context: &Context, image: &AnnouncedImage) -> Result<Vec<u8>, ErrorCode> {
    let (file, _) = match context.files.blobs.open(&image.content).await {
        Ok(opened) => opened,
        // Its 10 minutes ended in between, and the content left with it.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ErrorCode::UnknownUpload);
        }
        Err(error) => return Err(internal(error)),
    };
    let mut bytes = Vec::new();
    let mut file = file.take(MAX_THEME_BACKGROUND_BYTES);
    file.read_to_end(&mut bytes).await.map_err(internal)?;
    Ok(bytes)
}

/// The theme changed, `written` being the one stored: everyone hears of it,
/// then the previous image leaves the disk, whether they could be told or
/// not.
async fn changed(context: &Context, written: Option<ThemeId>) -> Result<(), ErrorCode> {
    let told = Teller::of(context).publish(written).await;
    files::collect(context).await;
    told
}
