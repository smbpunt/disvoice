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

/// F453: the list and its changes turn no camera on.
#[test]
fn the_list_says_when_it_changes_and_turns_nothing_on() {
    let fake = FakeCameras::default();
    let system: Arc<dyn CameraSystem> = Arc::new(fake.clone());
    let (sent, changes) = std::sync::mpsc::channel();
    system.follow(Box::new(move || {
        let _ = sent.send(());
    }));
    assert_eq!(system.cameras(), []);
    fake.plug(&[4, 7]);
    assert_eq!(changes.try_iter().count(), 1);
    let keys: Vec<_> = system.cameras().into_iter().map(|c| c.key).collect();
    assert_eq!(keys, [4, 7].map(FakeCameras::key));
    assert!(fake.lights().is_empty());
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

/// F449, F486: the launcher closed while the system asks the user: the opening
/// ends without an answer, and the camera is never on.
#[tokio::test]
async fn an_opening_given_up_while_the_user_is_asked_ends_by_itself() {
    let fake = FakeCameras::default();
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let (key, small) = (FakeCameras::key(1), definition(VideoDefinition::P480));
    fake.never_answer();
    let opening = {
        let cameras = cameras.clone();
        tokio::spawn(async move { cameras.open(&key, small).await })
    };
    while fake.openings_held() == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    opening.abort();
    let released = tokio::time::timeout(WAIT, cameras.released());
    released.await.expect("the opening still waits");
    assert!(fake.lights().is_empty());
}
