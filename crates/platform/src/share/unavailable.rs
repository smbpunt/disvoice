//! Sharing on a system with no implementation (Linux in V1.2): everything is
//! reported unavailable, nothing panics (F129).

use disvoice_client_core::media::{VideoDecoder, VideoEncoder};

use disvoice_protocol::ShareSource;

use super::{PickDone, ShareError, ShareSupport, UnavailableReason};

pub(crate) fn support() -> ShareSupport {
    ShareSupport::Unavailable(UnavailableReason::NotSupported)
}

pub(crate) fn system_version() -> Option<String> {
    None
}

pub(crate) fn pick(_kind: Option<ShareSource>, done: PickDone) {
    done(Err(ShareError::Unavailable(
        UnavailableReason::NotSupported,
    )));
}

pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    Err(ShareError::Unavailable(UnavailableReason::NotSupported))
}

pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    Err(ShareError::Unavailable(UnavailableReason::NotSupported))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use disvoice_client_core::media::MediaError;

    use super::*;

    #[test]
    fn everything_is_reported_unavailable_without_panicking() {
        assert_eq!(
            support(),
            ShareSupport::Unavailable(UnavailableReason::NotSupported)
        );
        assert_eq!(system_version(), None);
        let (sender, receiver) = channel();
        let done = move |result: Result<_, ShareError>| {
            let _ = sender.send(result.err().map(|error| error.to_string()));
        };
        pick(None, Box::new(done));
        let message = receiver.recv().unwrap().unwrap();
        assert!(message.contains("non pris en charge"), "{message}");
        assert!(matches!(
            video_encoder(),
            Err(ShareError::Unavailable(UnavailableReason::NotSupported))
        ));
        let error = MediaError::from(video_decoder().err().unwrap());
        assert!(matches!(error, MediaError::Unavailable(_)), "{error}");
    }
}
