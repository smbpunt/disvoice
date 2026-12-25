//! Fake cameras: a test sees at any time which one films, as its light would
//! show, and can make one refuse to open.

use std::sync::{Arc, Mutex};

use super::TestPattern;
use crate::media::{CameraSource, CaptureRequest, FrameSink, FrameSize, MediaError, ScreenSource};

/// What happened to the fake cameras, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Light {
    /// This camera opened.
    On(u8),
    /// This camera was released.
    Off(u8),
}

/// Cameras of a fake system, by the label of their image.
#[derive(Clone, Default)]
pub(crate) struct Cameras(Arc<Mutex<Vec<Light>>>);

impl Cameras {
    /// The camera `tag`, chosen but not opened.
    pub(crate) fn camera(&self, tag: u8) -> FakeCamera {
        FakeCamera {
            tag,
            cameras: self.clone(),
            film: None,
        }
    }

    /// Openings and releases so far.
    pub(crate) fn lights(&self) -> Vec<Light> {
        self.0.lock().unwrap().clone()
    }

    fn is_on(&self, tag: u8) -> bool {
        let lights = self.0.lock().unwrap();
        let mut mine = lights
            .iter()
            .filter(|light| matches!(light, Light::On(t) | Light::Off(t) if *t == tag));
        mine.next_back() == Some(&Light::On(tag))
    }
}

/// Fake camera: the labelled pattern, at the size and pace asked for.
pub(crate) struct FakeCamera {
    tag: u8,
    cameras: Cameras,
    film: Option<TestPattern>,
}

impl CameraSource for FakeCamera {
    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        // Like many real ones: taken, it does not open a second time.
        if self.cameras.is_on(self.tag) {
            return Err(MediaError::Unavailable("camera already in use".into()));
        }
        let mut film = TestPattern::new(FrameSize::FULL_HD, self.tag);
        film.start(request, sink)?;
        self.film = Some(film);
        self.cameras.0.lock().unwrap().push(Light::On(self.tag));
        Ok(())
    }
}

impl Drop for FakeCamera {
    fn drop(&mut self) {
        // Off once the last image is out, not before.
        if self.film.take().is_some() {
            self.cameras.0.lock().unwrap().push(Light::Off(self.tag));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::read_pattern;
    use super::*;
    use crate::media::traits::frame_feed;

    /// F486: a camera films from its start to its release only, in the
    /// preview alone, at the size asked for; taken, it does not open twice.
    #[tokio::test]
    async fn a_camera_films_from_its_start_to_its_release_only() {
        let cameras = Cameras::default();
        let request = CaptureRequest {
            max_size: FrameSize::new(640, 360).unwrap(),
            frame_rate: 30,
        };
        let mut camera = cameras.camera(6);
        assert!(cameras.lights().is_empty(), "chosen, not opened");
        let (sink, feed) = frame_feed();
        camera.start(request, sink).unwrap();
        assert_eq!(cameras.lights(), [Light::On(6)]);
        let mut preview = feed.preview();
        let seen = tokio::time::timeout(Duration::from_secs(30), preview.wait_for(Option::is_some));
        let frame = seen.await.unwrap().unwrap().clone().unwrap();
        assert_eq!(
            (read_pattern(&frame).0, frame.size()),
            (6, request.max_size)
        );

        let mut second = cameras.camera(6);
        assert!(second.start(request, frame_feed().0).is_err());
        drop(second);
        assert_eq!(cameras.lights(), [Light::On(6)], "the first goes on");
        drop(camera);
        assert_eq!(cameras.lights(), [Light::On(6), Light::Off(6)]);
        cameras.camera(6).start(request, frame_feed().0).unwrap();
    }
}
