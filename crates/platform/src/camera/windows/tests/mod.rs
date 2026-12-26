//! The whole chain of a camera under Windows, from the source to the preview
//! of `client-core`, with cameras made up for the tests (`fake`): no device is
//! opened. Media Foundation itself decodes, converts and dates.

mod fake;
mod pictures;

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use disvoice_client_core::media::{
    CameraAccess, CameraError, CameraKey, CameraList, CameraOption, CameraPermission, CameraSink,
    CameraSource, CameraSystem, Cameras, CamerasChanged, CaptureRequest, ColorRange, FrameSize,
    MediaError, OpenCamera, VideoFrame,
};
use disvoice_protocol::{VideoDefinition, WebcamDefinition};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::{
    MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED,
};
use windows::core::GUID;

use super::capture::{Capture, Device as _};
use super::library::{Library, apart};
use super::reader::Camera;
use super::stream::Event;
use fake::{AGE, Behaviour, FakeDevice, Shown};
use pictures::{HD, SIZE, bgra, jpeg, middles, nv12, shown, wanted, yuy2};

fn device(formats: Vec<Shown>, behaviour: Behaviour) -> FakeDevice {
    FakeDevice {
        formats: Arc::new(formats),
        behaviour,
        has_driver_dates: true,
        watch: Arc::default(),
    }
}

fn plain(behaviour: Behaviour) -> FakeDevice {
    device(vec![nv12(SIZE, (1, 2))], behaviour)
}

/// The camera `device`, alone in its list.
struct FakeSystem(FakeDevice);

impl CameraList for FakeSystem {
    fn cameras(&self) -> Vec<CameraOption> {
        Vec::new()
    }

    fn follow(&self, _changed: CamerasChanged) {}
}

impl CameraPermission for FakeSystem {
    fn access(&self) -> CameraAccess {
        CameraAccess::Granted
    }

    fn open_settings(&self) {}
}

impl CameraSystem for FakeSystem {
    fn camera(&self, _key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError> {
        Ok(Box::new(FakeCamera(self.0.clone(), None)))
    }
}

struct FakeCamera(FakeDevice, Option<Capture>);

impl CameraSource for FakeCamera {
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError> {
        let library = Library::load()?;
        self.1 = Some(Capture::open(library, self.0.clone(), request, sink)?);
        Ok(())
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap()
}

fn definition() -> WebcamDefinition {
    WebcamDefinition::new(VideoDefinition::P720).unwrap()
}

/// Opens `device` as the launcher does.
async fn open(device: &FakeDevice) -> Result<OpenCamera, MediaError> {
    let cameras = Cameras::new(Arc::new(FakeSystem(device.clone())));
    cameras.open(&CameraKey::new("fake"), definition()).await
}

/// First image of the preview of `device`.
fn filmed(device: &FakeDevice) -> Arc<VideoFrame> {
    runtime().block_on(async {
        let camera = open(device).await.unwrap();
        let image = camera.preview().borrow().clone();
        camera.close().await;
        image.unwrap()
    })
}

/// F471: whatever the camera gives, the picture arrives in the colours of the
/// chain, the right way up, not mirrored, and at its own size.
#[test]
fn the_picture_is_the_same_from_every_format() {
    let formats = [
        ("NV12, BT.709", nv12(SIZE, (1, 2))),
        ("NV12, BT.709, full", nv12(SIZE, (1, 1))),
        ("NV12, BT.601", nv12(SIZE, (2, 2))),
        ("YUY2, BT.709", yuy2(SIZE, (1, 2))),
        ("YUY2, BT.601", yuy2(SIZE, (2, 2))),
        ("YUY2, BT.709, HD", yuy2(HD, (1, 2))),
        ("YUY2, BT.601, HD", yuy2(HD, (2, 2))),
        ("BGRA", bgra(SIZE, false)),
        ("BGRA, bottom up", bgra(SIZE, true)),
        ("BGRA, HD", bgra(HD, false)),
        ("JPEG", jpeg((0, 0))),
        ("JPEG, BT.601", jpeg((2, 1))),
    ];
    let mut wrong = Vec::new();
    for (name, format) in formats {
        let size = format.size;
        let frame = filmed(&device(vec![format], Behaviour::Films));
        assert_eq!((frame.size().width(), frame.size().height()), size);
        let read = middles(&frame);
        let expected = wanted(frame.range());
        println!(
            "{name}: {:?}, read {read:?}, wanted {expected:?}",
            frame.range()
        );
        let values = read.iter().flatten().zip(expected.iter().flatten());
        if values.into_iter().any(|(a, b)| a.abs_diff(*b) > 5) {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// F471: the converter of Windows chooses the coding of RGB by the size, without
/// saying so: read right on both sides of its limit.
#[test]
fn an_rgb_picture_has_the_right_colours_at_every_size() {
    let sizes = [
        (640, 480),
        (720, 576),
        (720, 578),
        (800, 600),
        (1024, 576),
        (1280, 480),
        (480, 640),
        (360, 640),
    ];
    for size in sizes {
        let frame = filmed(&device(vec![bgra(size, false)], Behaviour::Films));
        let (read, expected) = (middles(&frame), wanted(frame.range()));
        let mut values = read.iter().flatten().zip(expected.iter().flatten());
        let is_right = values.all(|(a, b)| a.abs_diff(*b) <= 5);
        assert!(is_right, "{size:?}: {read:?}, not {expected:?}");
    }
}

/// F486: cameras opened and released without a pause, several at once, while
/// Media Foundation still works on their last images.
#[test]
fn cameras_opened_and_released_over_and_over_leave_nothing_at_work() {
    std::thread::scope(|scope| {
        for format in [nv12(SIZE, (1, 2)), yuy2(HD, (2, 2)), jpeg((0, 0))] {
            scope.spawn(move || {
                for _ in 0..15 {
                    let device = device(vec![format.clone()], Behaviour::Films);
                    filmed(&device);
                    assert_eq!(device.watch.released.load(SeqCst), 1);
                }
            });
        }
    });
}

/// F471: an upright picture stays upright, neither cropped nor enlarged.
#[test]
fn an_upright_picture_keeps_its_shape() {
    let frame = filmed(&device(vec![nv12((240, 320), (1, 2))], Behaviour::Films));
    assert_eq!(frame.size(), FrameSize::new(240, 320).unwrap());
    assert_eq!(middles(&frame), wanted(ColorRange::Limited));
}

/// F471: a format the system cannot convert leaves its place to the next one.
#[test]
fn a_format_nobody_can_read_is_left_out() {
    let unknown = GUID::from_u128(0x58585858_0000_0010_8000_00aa00389b71);
    let unreadable = Shown {
        size: (1280, 720),
        ..shown(unknown, (0, 0), vec![0; 16])
    };
    let frame = filmed(&device(
        vec![unreadable, nv12(SIZE, (1, 2))],
        Behaviour::Films,
    ));
    assert_eq!((frame.size().width(), frame.size().height()), SIZE);
}

/// F486: the instant of each image goes through the conversions of the system,
/// and is never later than the truth.
#[test]
fn an_image_is_read_with_the_instant_of_its_capture() {
    let formats = [
        ("NV12", nv12(SIZE, (1, 2))),
        ("YUY2", yuy2(SIZE, (2, 2))),
        ("BGRA", bgra(SIZE, true)),
        ("JPEG", jpeg((0, 0))),
    ];
    for (name, format) in formats {
        for has_driver_dates in [true, false] {
            let camera = FakeDevice {
                has_driver_dates,
                ..device(vec![format.clone()], Behaviour::Films)
            };
            let ages = apart(Library::load().unwrap(), |session| {
                Ok(ages(session, &camera))
            });
            let ages = ages.unwrap();
            println!("{name}, dates of the driver: {has_driver_dates}: {ages:?}");
            let least = Duration::from_nanos(AGE as u64 * 100) + Duration::from_millis(100);
            assert!(
                ages.iter().all(|age| *age >= least || !has_driver_dates),
                "{name}"
            );
            // The doubt alone: a time of the stream says no more.
            assert!(ages.iter().all(|age| *age >= Duration::from_millis(100)));
            assert!(
                ages.iter().all(|age| *age < Duration::from_secs(2)),
                "{name}"
            );
        }
    }
}

/// How old the first images of `camera` say they are when they are read.
fn ages(session: &super::library::Session, camera: &FakeDevice) -> Vec<Duration> {
    let Ok(source) = camera.open(session) else {
        panic!("not opened");
    };
    let (events, received) = channel();
    let request = CaptureRequest {
        max_size: FrameSize::FULL_HD,
        frame_rate: 30,
    };
    let Ok(mut camera) = Camera::open(session, source, request, events, || false) else {
        panic!("not started");
    };
    let mut ages = Vec::new();
    while ages.len() < 3 {
        let Ok(Event::Answer(answer)) = received.recv_timeout(Duration::from_secs(5)) else {
            panic!("no answer");
        };
        let Ok(image) = camera.take(answer) else {
            panic!("no image");
        };
        ages.extend(image.map(|(_, captured)| captured.elapsed()));
    }
    ages
}

/// F486: off at the end of its release, and nothing is filmed any more.
#[test]
fn a_camera_is_off_once_released() {
    let device = plain(Behaviour::Films);
    runtime().block_on(async {
        let camera = open(&device).await.unwrap();
        assert_eq!(device.watch.released.load(SeqCst), 0);
        camera.close().await;
        assert_eq!(device.watch.released.load(SeqCst), 1);
        // One request may have been under way.
        let images = device.watch.images.load(SeqCst);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(device.watch.images.load(SeqCst) <= images + 1);
    });
}

/// F449, F486: a camera that refuses says why, and is off.
#[test]
fn a_camera_that_refuses_says_why_and_is_released() {
    let reasons = [
        (E_ACCESSDENIED, CameraError::Denied),
        (MF_E_HW_MFT_FAILED_START_STREAMING, CameraError::Busy),
        (MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, CameraError::Gone),
    ];
    for (code, reason) in reasons {
        let device = plain(Behaviour::Refuses(code));
        let error = runtime().block_on(open(&device)).err();
        println!("{code:?}: {error:?}");
        assert!(matches!(error, Some(MediaError::Camera(found)) if found == reason));
        assert_eq!(device.watch.released.load(SeqCst), 1);
    }
}

/// F486: the launcher closed while the camera starts: off, without waiting for
/// an image.
#[test]
fn an_opening_given_up_turns_the_camera_off() {
    let device = plain(Behaviour::Mute);
    runtime().block_on(async {
        let cameras = Cameras::new(Arc::new(FakeSystem(device.clone())));
        let key = CameraKey::new("fake");
        let opening = cameras.open(&key, definition());
        let given_up = tokio::time::timeout(Duration::from_secs(1), opening).await;
        assert!(given_up.is_err());
        let released = tokio::time::timeout(Duration::from_secs(3), cameras.released());
        released.await.unwrap();
    });
    assert_eq!(device.watch.opened.load(SeqCst), 1);
    assert_eq!(device.watch.released.load(SeqCst), 1);
}

/// F453: unplugged or taken, with or without a word from its driver.
#[test]
fn a_camera_that_goes_away_ends_and_is_released() {
    let failing = Behaviour::Fails(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED);
    for behaviour in [failing, Behaviour::Vanishes] {
        let device = plain(behaviour);
        runtime().block_on(async {
            let camera = open(&device).await.unwrap();
            let mut ended = camera.ended();
            let ended = ended.wait_for(Option::is_some);
            let ended = tokio::time::timeout(Duration::from_secs(8), ended);
            assert!(ended.await.unwrap().is_ok());
            camera.close().await;
        });
        assert_eq!(device.watch.released.load(SeqCst), 1);
    }
}

/// F453: the list and its changes are read without opening anything.
#[test]
fn the_cameras_of_the_system_are_listed_and_followed() {
    let system = super::system().unwrap();
    system.follow(Box::new(|| {}));
    system.follow(Box::new(|| {}));
    let started = Instant::now();
    for camera in system.cameras() {
        assert!(!camera.key.as_str().is_empty());
        assert!(system.camera(&camera.key).is_ok());
    }
    println!("cameras listed in {:?}", started.elapsed());
    assert_eq!(system.access(), CameraAccess::Granted);
}

#[test]
fn a_camera_that_is_not_there_is_gone() {
    let refused = super::system()
        .unwrap()
        .camera(&CameraKey::new("no such camera"));
    let error = refused.err();
    assert!(matches!(error, Some(MediaError::Camera(CameraError::Gone))));
}
