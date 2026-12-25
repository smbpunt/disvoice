//! Fake cameras: a test sees at any time which one films, as its light would
//! show, when each image was captured, and can make them refuse a setting, open
//! slowly, deliver late or go away.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::VideoDefinition;

use super::{Feeder, pattern};
use crate::media::{
    CameraKey, CameraSink, CameraSource, CameraSystem, CaptureRequest, Delivery, FrameSize,
    MediaError,
};

/// What happened to the fake cameras, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Light {
    /// This camera opened.
    On(u8),
    /// This camera was released.
    Off(u8),
}

struct State {
    lights: Vec<Light>,
    /// Sizes asked for, refused ones included.
    asked: Vec<(u8, FrameSize)>,
    /// Images captured, by camera and number.
    captured: Vec<(u8, u32, Instant)>,
    /// What each camera refuses.
    refused: HashSet<(u8, FrameSize)>,
    /// Formats every camera has, from the smallest.
    formats: Vec<FrameSize>,
    /// Time between the capture of an image and its arrival.
    delay: Duration,
    /// The openings wait.
    held: bool,
    /// Openings waiting now.
    waiting: usize,
    /// Entry of the last camera opened.
    sink: Option<CameraSink>,
}

/// Cameras of a fake system, by the label of their image.
#[derive(Clone)]
pub(crate) struct FakeCameras(Arc<(Mutex<State>, Condvar)>);

impl Default for FakeCameras {
    fn default() -> Self {
        let formats = [
            VideoDefinition::P480,
            VideoDefinition::P720,
            VideoDefinition::P1080,
        ];
        Self::with_formats(formats.map(FrameSize::of).to_vec())
    }
}

impl FakeCameras {
    /// Cameras that only have these formats, from the smallest.
    pub(crate) fn with_formats(formats: Vec<FrameSize>) -> Self {
        let state = State {
            lights: Vec::new(),
            asked: Vec::new(),
            captured: Vec::new(),
            refused: HashSet::new(),
            formats,
            delay: Duration::ZERO,
            held: false,
            waiting: 0,
            sink: None,
        };
        Self(Arc::new((Mutex::new(state), Condvar::new())))
    }

    /// Key of the camera `tag`.
    pub(crate) fn key(tag: u8) -> CameraKey {
        CameraKey::new(&tag.to_string())
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.0.0.lock().unwrap());
        self.0.1.notify_all();
        result
    }

    /// Openings and releases so far.
    pub(crate) fn lights(&self) -> Vec<Light> {
        self.change(|state| state.lights.clone())
    }

    /// Does the camera `tag` film now?
    pub(crate) fn is_on(&self, tag: u8) -> bool {
        self.change(|state| state.is_on(tag))
    }

    /// Sizes asked of the cameras so far.
    pub(crate) fn asked(&self) -> Vec<(u8, FrameSize)> {
        self.change(|state| state.asked.clone())
    }

    /// Instant when the camera `tag` captured its image `index`, the last one
    /// if it was opened several times.
    pub(crate) fn captured_at(&self, tag: u8, index: u32) -> Instant {
        self.change(|state| {
            let mut images = state.captured.iter().rev();
            let image = images.find(|image| (image.0, image.1) == (tag, index));
            image.expect("image captured").2
        })
    }

    /// The camera `tag` refuses, or accepts again, to open in this definition.
    pub(crate) fn refuse(&self, tag: u8, definition: VideoDefinition, refused: bool) {
        let setting = (tag, FrameSize::of(definition));
        self.change(|state| {
            if refused {
                state.refused.insert(setting);
            } else {
                state.refused.remove(&setting);
            }
        });
    }

    /// The images arrive this long after their capture, from the next opening
    /// on.
    pub(crate) fn deliver_after(&self, delay: Duration) {
        self.change(|state| state.delay = delay);
    }

    /// The openings wait from now on, or go on.
    pub(crate) fn hold_openings(&self, held: bool) {
        self.change(|state| state.held = held);
    }

    /// Openings held right now.
    pub(crate) fn openings_held(&self) -> usize {
        self.change(|state| state.waiting)
    }

    /// The last camera opened is unplugged.
    pub(crate) fn unplug(&self) {
        let sink = self.change(|state| state.sink.clone());
        sink.expect("camera opened").end();
    }
}

impl State {
    fn is_on(&self, tag: u8) -> bool {
        let mut mine = self
            .lights
            .iter()
            .filter(|light| matches!(light, Light::On(t) | Light::Off(t) if *t == tag));
        mine.next_back() == Some(&Light::On(tag))
    }

    /// Smallest format that covers the request, or the largest.
    fn format(&self, wanted: FrameSize) -> Option<FrameSize> {
        let covers = |format: &&FrameSize| {
            format.width() >= wanted.width() && format.height() >= wanted.height()
        };
        let found = self.formats.iter().find(covers);
        found.or(self.formats.last()).copied()
    }
}

impl CameraSystem for FakeCameras {
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError> {
        let tag = key.as_str().parse();
        let tag = tag.map_err(|_| MediaError::Unavailable("no such camera".into()))?;
        Ok(Box::new(FakeCamera {
            tag,
            cameras: self.clone(),
            film: None,
        }))
    }
}

/// Fake camera: the labelled pattern, in one of its formats.
struct FakeCamera {
    tag: u8,
    cameras: FakeCameras,
    film: Option<Feeder>,
}

impl CameraSource for FakeCamera {
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError> {
        let (state, changed) = &*self.cameras.0;
        let mut state = state.lock().unwrap();
        state.waiting += 1;
        let mut state = changed.wait_while(state, |state| state.held).unwrap();
        state.waiting -= 1;
        state.asked.push((self.tag, request.max_size));
        // Like many real ones: taken, it does not open a second time.
        if state.is_on(self.tag) {
            return Err(MediaError::Unavailable("camera already in use".into()));
        }
        let refused = state.refused.contains(&(self.tag, request.max_size));
        let format = state.format(request.max_size).filter(|_| !refused);
        let format = format.ok_or(MediaError::Unavailable("setting refused".into()))?;
        state.lights.push(Light::On(self.tag));
        state.sink = Some(sink.clone());
        let film = Film {
            tag: self.tag,
            format,
            interval: Duration::from_secs(1) / request.frame_rate,
            delay: state.delay,
            cameras: self.cameras.clone(),
        };
        self.film = Some(Feeder::spawn(move |stop| {
            film.run(&sink, || stop.load(Ordering::Relaxed));
        }));
        Ok(())
    }
}

impl Drop for FakeCamera {
    fn drop(&mut self) {
        // Off once the last image is out, not before.
        if self.film.take().is_some() {
            let tag = self.tag;
            self.cameras
                .change(|state| state.lights.push(Light::Off(tag)));
        }
    }
}

struct Film {
    tag: u8,
    format: FrameSize,
    interval: Duration,
    delay: Duration,
    cameras: FakeCameras,
}

impl Film {
    fn run(self, sink: &CameraSink, stopped: impl Fn() -> bool) {
        let start = Instant::now();
        let mut on_its_way = VecDeque::new();
        for index in 0u32.. {
            if stopped() {
                return;
            }
            let captured = Instant::now();
            self.cameras
                .change(|state| state.captured.push((self.tag, index, captured)));
            let frame = pattern(self.format, self.tag, index);
            let frame = frame.with_timestamp(captured - start);
            on_its_way.push_back((frame, captured));
            while let Some((frame, captured)) =
                on_its_way.pop_front_if(|(_, captured)| captured.elapsed() >= self.delay)
            {
                if sink.push(frame, captured) == Delivery::Closed {
                    return;
                }
            }
            let next = start + self.interval * (index + 1);
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::WebcamDefinition;

    use super::super::read_pattern;
    use super::*;
    use crate::media::camera::camera_feed;
    use crate::media::{Cameras, OpenCamera};

    const WAIT: Duration = Duration::from_secs(30);

    fn definition(definition: VideoDefinition) -> WebcamDefinition {
        WebcamDefinition::new(definition).unwrap()
    }

    async fn off(cameras: &FakeCameras, tag: u8) {
        let off = async {
            while cameras.is_on(tag) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(WAIT, off)
            .await
            .expect("still filming");
    }

    async fn seen(camera: &OpenCamera) -> (u8, FrameSize) {
        let mut preview = camera.preview();
        let seen = tokio::time::timeout(WAIT, preview.wait_for(Option::is_some));
        let frame = seen.await.unwrap().unwrap().clone().unwrap();
        (read_pattern(&frame).0, frame.size())
    }

    /// F486: a camera films from its opening to its release only, in the
    /// preview alone; taken, it does not open twice: the second opening waits
    /// for the release of the first.
    #[tokio::test]
    async fn a_camera_films_from_its_opening_to_its_release_only() {
        let fake = FakeCameras::default();
        let cameras = Cameras::new(Arc::new(fake.clone()));
        let (key, small) = (FakeCameras::key(6), definition(VideoDefinition::P480));
        let mut chosen = fake.camera(&key).unwrap();
        assert!(fake.lights().is_empty(), "chosen, not opened");
        let camera = cameras.open(&key, small).await.unwrap();
        assert_eq!(fake.lights(), [Light::On(6)]);
        let size = FrameSize::of(VideoDefinition::P480);
        assert_eq!(seen(&camera).await, (6, size));

        let request = CaptureRequest {
            max_size: size,
            frame_rate: 30,
        };
        assert!(chosen.start(request, camera_feed().0).is_err());
        drop(chosen);
        assert_eq!(fake.lights(), [Light::On(6)], "the first goes on");
        drop(camera);
        let camera = cameras.open(&key, small).await.unwrap();
        let lights = [Light::On(6), Light::Off(6), Light::On(6)];
        assert_eq!(fake.lights(), lights);
        camera.close().await;
        assert!(!fake.is_on(6), "off when the closing returns");
    }

    /// F471: read in the format just above, or in the largest one.
    #[tokio::test]
    async fn a_camera_is_read_in_the_format_just_above() {
        let size = |width, height| FrameSize::new(width, height).unwrap();
        let formats = vec![size(640, 480), size(1600, 1200)];
        let fake = FakeCameras::with_formats(formats);
        let cameras = Cameras::new(Arc::new(fake.clone()));
        let key = FakeCameras::key(2);
        for definition in [VideoDefinition::P720, VideoDefinition::P1080] {
            let definition = WebcamDefinition::new(definition).unwrap();
            let camera = cameras.open(&key, definition).await.unwrap();
            assert_eq!(seen(&camera).await, (2, size(1600, 1200)));
            camera.close().await;
        }
    }

    /// F486: an opening nobody waits for any more leaves the camera off,
    /// whether it had begun or not.
    #[tokio::test]
    async fn an_opening_given_up_leaves_no_camera_on() {
        let fake = FakeCameras::default();
        let cameras = Cameras::new(Arc::new(fake.clone()));
        let (key, small) = (FakeCameras::key(1), definition(VideoDefinition::P480));
        fake.hold_openings(true);
        let opening = {
            let (cameras, key) = (cameras.clone(), key.clone());
            tokio::spawn(async move { cameras.open(&key, small).await })
        };
        while fake.openings_held() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Another one waits for its turn.
        let second = {
            let (cameras, key) = (cameras.clone(), key.clone());
            tokio::spawn(async move { cameras.open(&key, small).await })
        };
        opening.abort();
        second.abort();
        fake.hold_openings(false);
        let _ = (opening.await, second.await);
        // Its turn comes once the first is released.
        let third = cameras.open(&key, small).await.unwrap();
        let lights = [Light::On(1), Light::Off(1), Light::On(1)];
        assert_eq!(fake.lights(), lights);
        drop(third);
        off(&fake, 1).await;
    }
}
