//! Access to the cameras (F449): read at any time, asked at the first opening
//! only.

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use block2::RcBlock;
use disvoice_client_core::media::{CameraAccess, CameraError, CameraSink, MediaError};
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeVideo};

/// Pace at which a question left without an answer checks that someone still
/// waits for the camera.
const CHECK: Duration = Duration::from_millis(100);

/// Reads the access; asks nothing.
pub(super) fn read() -> CameraAccess {
    // SAFETY: constant of AVFoundation, the media type this method accepts; it
    // only reads a state, from any thread.
    let status = unsafe {
        AVMediaTypeVideo.map(|video| AVCaptureDevice::authorizationStatusForMediaType(video))
    };
    match status {
        Some(AVAuthorizationStatus::NotDetermined) => CameraAccess::NotAsked,
        Some(AVAuthorizationStatus::Authorized) => CameraAccess::Granted,
        // Refused, or forbidden by the administrator of the Mac.
        _ => CameraAccess::Denied,
    }
}

/// Obtains the access before an opening: without it, the camera would give
/// black images. Asks the user if they never were, and waits for the answer as
/// long as `sink` is wanted.
pub(super) fn obtain(sink: &CameraSink) -> Result<(), MediaError> {
    let granted = match read() {
        CameraAccess::Granted => true,
        CameraAccess::Denied => false,
        CameraAccess::NotAsked => answer(&ask(), || sink.is_closed())?,
    };
    if granted {
        Ok(())
    } else {
        Err(CameraError::Denied.into())
    }
}

/// Makes the system ask the user; the answer comes from any thread. The
/// application must have its `NSCameraUsageDescription`, or macOS ends it.
fn ask() -> Receiver<bool> {
    let (sent, answer) = channel();
    let done = RcBlock::new(move |granted: Bool| {
        // Nobody waits any more: the next opening reads the access again.
        let _ = sent.send(granted.as_bool());
    });
    // SAFETY: constant of AVFoundation, the media type this method accepts;
    // the block only holds a channel end, which can be used from the thread
    // that calls it, and the system keeps its own copy.
    unsafe {
        if let Some(video) = AVMediaTypeVideo {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &done);
        }
    }
    answer
}

/// Waits for the answer; [`MediaError::Stopped`] if the opening is given up
/// first, or if no answer will come.
fn answer(answer: &Receiver<bool>, given_up: impl Fn() -> bool) -> Result<bool, MediaError> {
    loop {
        match answer.recv_timeout(CHECK) {
            // Given up at the same time: not opened, even granted (F486).
            Ok(granted) if !given_up() => return Ok(granted),
            Err(RecvTimeoutError::Timeout) if !given_up() => {}
            Ok(_) | Err(_) => return Err(MediaError::Stopped),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_the_user_is_waited_for() {
        for granted in [true, false] {
            let (sent, received) = channel();
            let user = std::thread::spawn(move || {
                std::thread::sleep(CHECK * 2);
                sent.send(granted)
            });
            assert_eq!(answer(&received, || false).ok(), Some(granted));
            user.join().unwrap().unwrap();
        }
    }

    /// F486: the launcher closed before the answer: no camera, even granted.
    #[test]
    fn a_question_nobody_waits_for_opens_nothing() {
        let (sent, received) = channel();
        let given_up = |result| matches!(result, Err(MediaError::Stopped));
        assert!(given_up(answer(&received, || true)));
        sent.send(true).unwrap();
        assert!(given_up(answer(&received, || true)));
        drop(sent);
        assert!(given_up(answer(&received, || false)));
    }
}
