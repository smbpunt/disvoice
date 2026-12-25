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
    CameraAccess, CameraError, CameraKey, CameraList, CameraOption, CameraPermission, CameraSink,
    CameraSource, CameraSystem, CamerasChanged, CaptureRequest, Delivery, FrameSize, MediaError,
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
    /// Cameras plugged in, by label.
    plugged: Vec<u8>,
    /// Told when that list changes.
    follower: Option<Arc<CamerasChanged>>,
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
    /// What the system answers of the access (F449).
    access: CameraAccess,
    /// Times its settings were opened.
    settings_opened: usize,
    /// The user does not answer the question of the system (F449).
    asking: bool,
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
            plugged: Vec::new(),
            follower: None,
            lights: Vec::new(),
            asked: Vec::new(),
            captured: Vec::new(),
            refused: HashSet::new(),
            formats,
            delay: Duration::ZERO,
            held: false,
            access: CameraAccess::Granted,
            settings_opened: 0,
            asking: false,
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

    /// The openings wait for an answer that does not come, until they are
    /// given up.
    pub(crate) fn never_answer(&self) {
        self.change(|state| state.asking = true);
    }

    /// What the system answers of the access from now on; refused, no camera
    /// opens.
    pub(crate) fn set_access(&self, access: CameraAccess) {
        self.change(|state| state.access = access);
    }

    /// Times the settings of the system were opened.
    pub(crate) fn settings_opened(&self) -> usize {
        self.change(|state| state.settings_opened)
    }

    /// Openings held right now.
    pub(crate) fn openings_held(&self) -> usize {
        self.change(|state| state.waiting)
    }

    /// Only these cameras are plugged in from now on.
    pub(crate) fn plug(&self, tags: &[u8]) {
        let follower = self.change(|state| {
            state.plugged = tags.to_vec();
            state.follower.clone()
        });
        if let Some(changed) = follower {
            changed();
        }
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

impl CameraList for FakeCameras {
    fn cameras(&self) -> Vec<CameraOption> {
        let option = |tag: &u8| CameraOption {
            key: Self::key(*tag),
            name: format!("Camera {tag}"),
        };
        self.change(|state| state.plugged.iter().map(option).collect())
    }

    fn follow(&self, changed: CamerasChanged) {
        self.change(|state| state.follower = Some(Arc::new(changed)));
    }
}

impl CameraPermission for FakeCameras {
    fn access(&self) -> CameraAccess {
        self.change(|state| state.access)
    }

    fn open_settings(&self) {
        self.change(|state| state.settings_opened += 1);
    }
}

impl CameraSystem for FakeCameras {
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError> {
        let tag = key.as_str().parse().map_err(|_| CameraError::Gone)?;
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
        while state.asking && !sink.is_closed() {
            let wait = changed.wait_timeout(state, Duration::from_millis(5));
            state = wait.unwrap().0;
        }
        state.waiting -= 1;
        if state.asking {
            return Err(MediaError::Stopped);
        }
        state.asked.push((self.tag, request.max_size));
        if state.access == CameraAccess::Denied {
            return Err(CameraError::Denied.into());
        }
        // Like many real ones: taken, it does not open a second time.
        if state.is_on(self.tag) {
            return Err(CameraError::Busy.into());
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
mod tests;
