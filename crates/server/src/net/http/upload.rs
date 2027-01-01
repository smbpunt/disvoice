//! `PUT /uploads/<id>[/thumbnail]` (F233): the announced length is checked
//! before the first byte, then the body goes to the disk as it arrives. The
//! session closing, `cancel_upload`, the right lost (F607) or 30 s without a
//! byte cut it, and what was received is erased.

use disvoice_protocol::UploadId;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::header;
use hyper::{Request, Response, StatusCode};

use super::access::Grant;
use super::response::{self, Body};
use super::target::Refusal;
use crate::files::{
    BlobHash, BlobStore, DiskBlobs, Part, PartRefusal, ReceiveError, Received, Signature, Transfer,
    complete_part, receive, start_part,
};
use crate::net::Context;

/// Announced length of the request; hyper has already refused a repeated or
/// unreadable one, and dropped it under `Transfer-Encoding`.
fn content_length(request: &Request<Incoming>) -> Option<u64> {
    let value = request.headers().get(header::CONTENT_LENGTH)?;
    value.to_str().ok()?.parse().ok()
}

/// Answer to a part that cannot be received; a storage error closes the
/// connection.
fn refused(refusal: PartRefusal) -> Result<Response<Body>, std::io::Error> {
    match refusal {
        PartRefusal::NotFound => Ok(response::refused(Refusal::NotFound)),
        PartRefusal::Conflict => Ok(response::refused(Refusal::Conflict)),
        PartRefusal::Store(error) => Err(std::io::Error::other(error)),
    }
}

/// Receives the body of the request into a new content; cut by the end of
/// the session, `cancel_upload` or the idle delay.
async fn receive_part(
    context: &Context,
    request: Request<Incoming>,
    (grant, transfer): (&mut Grant, &mut Transfer),
    (id, expected): (UploadId, u64),
) -> Result<(<DiskBlobs as BlobStore>::Writer, BlobHash, Signature), std::io::Error> {
    let stop = async {
        tokio::select! {
            () = grant.closed() => {}
            () = transfer.cancelled() => {}
        }
    };
    let body = request.into_body().into_data_stream();
    let idle = context.files.idle_timeout;
    let received = receive(&context.files.blobs, body, expected, stop, idle).await;
    received.map_err(|error: ReceiveError| {
        tracing::debug!("upload {id} abandoned: {error}");
        std::io::Error::other(error)
    })
}

/// Receives part `part` of upload `id`. `Err`: hyper closes the connection
/// without an answer.
pub(crate) async fn upload(
    context: &Context,
    request: Request<Incoming>,
    mut grant: Grant,
    (id, part): (UploadId, Part),
) -> Result<Response<Body>, std::io::Error> {
    let Some(length) = content_length(&request) else {
        return Ok(response::refused(Refusal::LengthRequired));
    };
    let caller = (grant.session.key, context.clock.now());
    let transfers = context.files.transfers.clone();
    let started = context
        .database
        .call(move |store| start_part((&*store, &transfers), caller, (id, part)));
    // A part in progress on another connection is a conflict, whatever the
    // announced length.
    let (expected, mut transfer) = match started.await.map_err(std::io::Error::other)? {
        Ok(started) => started,
        Err(refusal) => return refused(refusal),
    };
    if length != expected {
        return Ok(response::refused(Refusal::PayloadTooLarge));
    }
    let (writer, hash, signature) = receive_part(
        context,
        request,
        (&mut grant, &mut transfer),
        (id, expected),
    )
    .await?;
    let (part, size) = ((id, part), expected);
    let recorded = complete_part(
        context,
        Received {
            part,
            writer,
            hash,
            size,
            signature,
        },
    )
    .await
    .map_err(|_| std::io::Error::other("part not recorded"))?;
    drop(transfer);
    Ok(match recorded {
        true => response::empty(StatusCode::NO_CONTENT),
        // Cut as its last byte arrived: nothing of it was kept.
        false => response::refused(Refusal::NotFound),
    })
}
