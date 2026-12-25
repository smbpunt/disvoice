//! Thread of a camera that films. It owns its objects, COM and Media
//! Foundation, from the opening until the camera is off. Dropping the
//! [`Capture`] waits for that, however long the driver takes (F486).

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use disvoice_client_core::media::{
    CameraError, CameraSink, CaptureRequest, MediaError, VideoFrame,
};
use windows::Win32::Media::MediaFoundation::IMFMediaSource;

use super::failure::Failed;
use super::library::{Library, Session};
use super::reader::Camera;
use super::stream::Event;

/// Pace at which an opening checks that someone still waits for the camera.
const CHECK: Duration = Duration::from_millis(100);

/// Time a camera has to give its first image.
const FIRST_IMAGE: Duration = Duration::from_secs(10);

/// Silence after which a camera is looked for in the list: some drivers do not
/// say that it was unplugged.
const SILENCE: Duration = Duration::from_secs(2);

/// Camera to open: one of the list, or that of a test.
pub(super) trait Device: Send + 'static {
    /// Opens it, without starting it.
    fn open(&self, session: &Session) -> Result<IMFMediaSource, Failed>;

    /// Is it still plugged in?
    fn is_present(&self, session: &Session) -> bool;
}

/// Camera open; dropped, it is off.
pub(super) struct Capture {
    events: Sender<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.events.send(Event::Stop);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("thread of a camera lost");
        }
    }
}

impl Capture {
    /// Opens `device` and waits for its first image: a refusal, or another
    /// application that has it, is only told then. On an error, the camera is
    /// already off. `sink` is told if it goes away later.
    pub(super) fn open(
        library: Library,
        device: impl Device,
        request: CaptureRequest,
        sink: CameraSink,
    ) -> Result<Self, MediaError> {
        let (events, received) = channel();
        let (opened, answer) = channel();
        let shot = Shot {
            device,
            request,
            sink,
            events: events.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("disvoice-camera".into())
            .spawn(move || shot.run(library, received, &opened))
            .map_err(|error| MediaError::Unavailable(format!("thread: {error}")))?;
        let capture = Self {
            events,
            thread: Some(thread),
        };
        // Without an answer, the thread is lost.
        answer.recv().unwrap_or(Err(MediaError::Stopped))?;
        Ok(capture)
    }
}

/// What the thread of a camera works with.
struct Shot<D> {
    device: D,
    request: CaptureRequest,
    sink: CameraSink,
    events: Sender<Event>,
}

impl<D: Device> Shot<D> {
    fn run(
        self,
        library: Library,
        received: Receiver<Event>,
        opened: &Sender<Result<(), MediaError>>,
    ) {
        let session = match Session::start(library) {
            Ok(session) => session,
            Err(error) => {
                let _ = opened.send(Err(error));
                return;
            }
        };
        // After the session: the images left in it are freed before.
        let received = received;
        let is_present = || self.device.is_present(&session);
        let mut camera = match self.light(&session, &received) {
            Ok(camera) => camera,
            Err(failed) => {
                let _ = opened.send(Err(failed.explain(is_present)));
                return;
            }
        };
        if opened.send(Ok(())).is_err() {
            return;
        }
        if let Err(failed) = self.film(&mut camera, &received, is_present) {
            let reason = failed.explain(is_present);
            tracing::info!("camera stopped: {reason}");
            self.sink.end();
        }
    }

    /// Opens the camera, up to its first image.
    fn light(&self, session: &Session, received: &Receiver<Event>) -> Result<Camera, Failed> {
        let is_given_up = || self.sink.is_closed();
        let source = self.device.open(session)?;
        let events = self.events.clone();
        let mut camera = Camera::open(session, source, self.request, events, is_given_up)?;
        let asked = Instant::now();
        loop {
            match received.recv_timeout(CHECK) {
                _ if is_given_up() => return Err(MediaError::Stopped.into()),
                Ok(Event::Answer(answer)) => {
                    if self.hand_over(camera.take(answer)?) {
                        return Ok(camera);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    return Err(MediaError::Stopped.into());
                }
            }
            if asked.elapsed() > FIRST_IMAGE {
                return Err(MediaError::Unavailable("no image".into()).into());
            }
        }
    }

    /// Films until nobody wants the camera; an error if it goes away first.
    fn film(
        &self,
        camera: &mut Camera,
        received: &Receiver<Event>,
        is_present: impl Fn() -> bool,
    ) -> Result<(), Failed> {
        loop {
            match received.recv_timeout(SILENCE) {
                Ok(Event::Answer(answer)) => {
                    self.hand_over(camera.take(answer)?);
                }
                Err(RecvTimeoutError::Timeout) if is_present() => {}
                Err(RecvTimeoutError::Timeout) => {
                    return Err(CameraError::Gone.into());
                }
                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    /// Gives an image to the preview or to the channel; `false` without one.
    fn hand_over(&self, image: Option<(VideoFrame, Instant)>) -> bool {
        let Some((frame, captured)) = image else {
            return false;
        };
        self.sink.push(frame, captured);
        true
    }
}
