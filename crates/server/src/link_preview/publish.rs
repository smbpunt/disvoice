//! A preview obtained becomes part of its message: its pictures are
//! written as contents (outside any member quota, F389), the preview is
//! written if it still may be (`store::write`), then sent to those who
//! read the message (F391, F428), and to nobody else.

use disvoice_protocol::{LinkPreviewEvent, MessageId, PreviewUrl, ServerMessage};
use sha2::{Digest, Sha256};

use super::link::Link;
use super::log::Cause;
use super::picture::Encoded;
use super::pipeline::Fetched;
use super::store::{self, Written};
use super::stored::{StoredContent, StoredPicture, StoredPreview};
use crate::chat::{About, broadcast};
use crate::files::{BlobHash, BlobStore, BlobWriter, DiskBlobs};
use crate::net::Context;
use crate::random;

/// Contents written in the temporary folder, to put in place.
type Staged = Vec<(<DiskBlobs as BlobStore>::Writer, BlobHash)>;

/// Writes `encoded` in the temporary folder under a new identifier.
async fn stage(
    context: &Context,
    encoded: Encoded,
    staged: &mut Staged,
) -> Result<StoredPicture, Cause> {
    let mut hasher = Sha256::new();
    hasher.update(&encoded.bytes);
    let hash = BlobHash::finish(hasher);
    let mut writer = context
        .files
        .blobs
        .create()
        .await
        .map_err(|_| Cause::Disk)?;
    writer
        .write(&encoded.bytes)
        .await
        .map_err(|_| Cause::Disk)?;
    staged.push((writer, hash.clone()));
    Ok(StoredPicture {
        id: random::preview_picture_id().map_err(|_| Cause::Disk)?,
        hash,
        size: u64::try_from(encoded.bytes.len()).unwrap_or(u64::MAX),
        width: encoded.width,
        height: encoded.height,
    })
}

/// Writes the preview `fetched` of message `id`, whose link is `url`, then
/// sends it to the readers of the message.
pub(crate) async fn publish(
    context: &Context,
    (id, url): (MessageId, PreviewUrl),
    link: &Link,
    fetched: Fetched,
) -> Result<(), Cause> {
    let mut staged = Staged::new();
    let content = match fetched {
        Fetched::Card { card, thumbnail } => {
            let thumbnail = match thumbnail {
                Some(encoded) => Some(stage(context, encoded, &mut staged).await?),
                None => None,
            };
            StoredContent::card(card, thumbnail)
        }
        Fetched::Image { thumbnail, picture } => StoredContent::Image {
            thumbnail: stage(context, thumbnail, &mut staged).await?,
            picture: stage(context, picture, &mut staged).await?,
        },
    };
    let preview = StoredPreview {
        address: link.address().clone(),
        host: link.host().clone(),
        loaded_at: context.clock.now(),
        content,
    };
    let record = move |db: &mut _| store::write(db, id, &url, preview);
    let written = crate::files::place(context, staged, record)
        .await
        .map_err(|_| Cause::Storage)?;
    announce(context, id, written).await
}

/// Sends a preview written to the readers of its message (F391, F428).
pub(crate) async fn announce(
    context: &Context,
    id: MessageId,
    written: Written,
) -> Result<(), Cause> {
    let (channel, preview) = match written {
        Written::Added { channel, preview } => (channel, preview),
        Written::Discarded(discarded) => return Err(Cause::Discarded(discarded)),
    };
    let event = LinkPreviewEvent::LinkPreviewAdded {
        channel_id: channel,
        message_id: id,
        preview,
    };
    let message = ServerMessage::LinkPreview(event);
    broadcast(context, channel, About::Message(id), message)
        .await
        .map_err(|_| Cause::Storage)
}
