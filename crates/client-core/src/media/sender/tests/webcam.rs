//! The webcam on its way out (F456, F471, F486): nothing of a camera before
//! "Share" nor captured before it, one capture for the preview and the channel,
//! nothing of the old camera after the new one, and a camera released as soon
//! as nothing uses it any more.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoDefinition, VideoKind, VideoLimits, VideoVersion, WebcamDefinition};

use super::super::{Cameras, OpenCamera, Retuned, WebcamSender};
use super::rig::{
    FULL, FakeSession, LIGHT, NoteCodecs, Notebook, QUIET, Rig, WAIT, until, versions,
};
use crate::media::fake::camera::{FakeCameras, Light};
use crate::media::fake::read_pattern;
use crate::media::{FrameSize, MediaError};

const BOTH: [VideoVersion; 2] = [FULL, LIGHT];

pub(super) fn definition(definition: VideoDefinition) -> WebcamDefinition {
    WebcamDefinition::new(definition).unwrap()
}

fn hd() -> WebcamDefinition {
    definition(VideoDefinition::P720)
}

async fn open(cameras: &Cameras, tag: u8, definition: WebcamDefinition) -> OpenCamera {
    let opened = cameras.open(&FakeCameras::key(tag), definition).await;
    opened.unwrap()
}

/// Number of an image of this camera seen in its preview.
async fn previewed(camera: &OpenCamera) -> u32 {
    let mut preview = camera.preview();
    let seen = tokio::time::timeout(WAIT, preview.wait_for(Option::is_some));
    let frame = seen.await.unwrap().unwrap().clone().unwrap();
    read_pattern(&frame).1
}

/// "Share" on this camera, both versions being received.
fn share(notebook: &Arc<Notebook>, camera: OpenCamera) -> Rig<WebcamSender> {
    let codecs = Arc::new(NoteCodecs(Arc::clone(notebook)));
    let limits = VideoLimits::default();
    let mut sender = WebcamSender::start(camera, codecs, limits, versions(&BOTH)).unwrap();
    let session = FakeSession::of(VideoKind::Webcam, sender.video.bell(), 10_000);
    sender.video.plug(session.outlet());
    Rig::of(sender, session)
}

/// Camera `tag` opened, then shared.
pub(super) async fn film(
    fake: &FakeCameras,
    notebook: &Arc<Notebook>,
    tag: u8,
    definition: WebcamDefinition,
) -> (Cameras, Rig<WebcamSender>) {
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let camera = open(&cameras, tag, definition).await;
    let rig = share(notebook, camera);
    (cameras, rig)
}

fn off(fake: &FakeCameras, tag: u8) {
    until("the camera released", || !fake.is_on(tag));
}

/// F486: while the camera is in the launcher, nothing of it is encoded, not
/// even an encoder opened. The first image sent, on both versions, was captured
/// after the click, although the camera then delivers for a while images it had
/// captured before.
#[tokio::test]
async fn the_first_image_sent_is_captured_after_the_click() {
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    fake.deliver_after(Duration::from_millis(400));
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let camera = open(&cameras, 1, hd()).await;
    previewed(&camera).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(notebook.open.load(Ordering::Relaxed), 0);
    assert!(notebook.shots().is_empty(), "encoded before \"Share\"");
    let last = previewed(&camera).await;

    // Witness: the same recorders see what goes out from now on.
    let click = Instant::now();
    let mut rig = share(&notebook, camera);
    rig.wait_sent(1, 3, &BOTH);
    for shot in notebook.shots() {
        assert!(fake.captured_at(1, shot.index) >= click, "{shot:?}");
        assert!(shot.index > last + 1, "nothing was on its way: {shot:?}");
    }
    assert!(BOTH.map(|version| rig.sent_on(version)[0].keyframe) == [true; 2]);
    assert_eq!(fake.lights(), [Light::On(1)], "one capture for both uses");
    // F459: my own webcam shows what goes out, as it was captured.
    let shown = rig.sender.video.shown().borrow().clone().unwrap();
    assert_eq!(read_pattern(&shown).0, 1);
}

/// F456, F486: another camera, in its preview while the first one films:
/// nothing of it goes out before "Share"; then nothing of the first one, in
/// either version, although its images were still on their way.
#[tokio::test]
async fn another_camera_leaves_no_image_of_the_old_one_behind_it() {
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    fake.deliver_after(Duration::from_millis(200));
    let (cameras, mut rig) = film(&fake, &notebook, 1, hd()).await;
    rig.wait_sent(1, 3, &BOTH);
    let camera = open(&cameras, 2, hd()).await;
    previewed(&camera).await;
    let seen = rig.sent_on(FULL).len();
    rig.wait_sent(1, seen + 3, &BOTH);
    assert!(notebook.shots().iter().all(|shot| shot.tag == 1));
    assert!(rig.sent.iter().all(|shot| shot.tag == 1));

    let click = Instant::now();
    rig.sender.replace(camera).unwrap();
    rig.wait_sent(2, 3, &BOTH);
    std::thread::sleep(QUIET);
    rig.collect();
    let after = rig.sent.iter().skip_while(|shot| shot.tag != 2);
    assert!(after.clone().all(|shot| shot.tag == 2), "{:?}", rig.sent);
    for version in BOTH {
        let sent = rig.sent_on(version);
        let first = sent.iter().find(|shot| shot.tag == 2).unwrap();
        assert!(first.keyframe, "{first:?}");
        assert!(fake.captured_at(2, first.index) >= click, "{first:?}");
        assert!(sent.is_sorted_by(|a, b| a.at < b.at), "{sent:?}");
    }
    off(&fake, 1);
    assert!(fake.is_on(2));
}

/// F456: a new camera unplugged before the click changes nothing: the first one
/// goes on, the other is released.
#[tokio::test]
async fn the_old_camera_goes_on_when_the_new_one_went_away() {
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    let (cameras, mut rig) = film(&fake, &notebook, 1, hd()).await;
    let camera = open(&cameras, 2, hd()).await;
    fake.unplug();
    assert!(rig.sender.replace(camera).is_err());
    let seen = rig.sent_on(FULL).len();
    rig.wait_sent(1, seen + 3, &BOTH);
    assert!(rig.sent.iter().all(|shot| shot.tag == 1));
    assert!(rig.sender.video.ended().borrow().is_none());
    off(&fake, 2);
    assert!(fake.is_on(1));
}

/// Asks the camera that films for another definition, as the client does.
async fn retune(
    cameras: &Cameras,
    rig: &mut Rig<WebcamSender>,
    wanted: VideoDefinition,
) -> Option<MediaError> {
    let camera = rig.sender.lend_camera().expect("a camera that films");
    match cameras.retune(camera, definition(wanted)).await {
        Retuned::Applied(camera) => {
            rig.sender.replace(camera).unwrap();
            None
        }
        Retuned::Kept(camera, refusal) => {
            rig.sender.replace(camera).unwrap();
            Some(refusal)
        }
        Retuned::Lost(error) => panic!("the camera is lost: {error}"),
    }
}

/// F456, F471: another definition of the camera that films, which cannot open
/// twice: released, then opened in the new one. Refused, the previous one comes
/// back, and the webcam goes on.
#[tokio::test]
async fn a_refused_definition_gives_the_previous_one_back() {
    use VideoDefinition::{P480, P720, P1080};
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    let (cameras, mut rig) = film(&fake, &notebook, 1, hd()).await;
    rig.wait_sent(1, 1, &BOTH);

    let before = notebook.shots().len();
    assert!(retune(&cameras, &mut rig, P480).await.is_none());
    until("images in the new definition", || {
        let sizes = notebook.sizes_since(before);
        sizes.contains(&FrameSize::of(P480))
    });

    fake.refuse(1, P1080, true);
    let sent = rig.sent_on(FULL).len();
    let refusal = retune(&cameras, &mut rig, P1080).await;
    assert!(matches!(refusal, Some(MediaError::Unavailable(_))));
    let before = notebook.shots().len();
    rig.wait_sent(1, sent + 3, &BOTH);
    let sizes = notebook.sizes_since(before);
    assert!(sizes.contains(&FrameSize::of(P480)), "{sizes:?}");
    assert!(!sizes.contains(&FrameSize::of(P720)), "{sizes:?}");

    let asked = [P720, P480, P1080, P480].map(|size| (1, FrameSize::of(size)));
    assert_eq!(fake.asked(), asked);
    let (on, off) = (Light::On(1), Light::Off(1));
    assert_eq!(fake.lights(), [on, off, on, off, on], "never opened twice");
}

/// F486: neither the new definition nor the previous one: the camera stays off.
#[tokio::test]
async fn a_camera_that_opens_no_more_stays_off() {
    use VideoDefinition::{P720, P1080};
    let fake = FakeCameras::default();
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let camera = open(&cameras, 1, hd()).await;
    fake.refuse(1, P720, true);
    fake.refuse(1, P1080, true);
    let lost = cameras.retune(camera, definition(P1080)).await;
    assert!(matches!(lost, Retuned::Lost(_)), "{lost:?}");
    assert_eq!(fake.lights(), [Light::On(1), Light::Off(1)]);
}

/// F486: the webcam turned off while its camera changes its definition: the
/// opening under way leaves it off.
#[tokio::test]
async fn a_change_of_definition_given_up_leaves_the_camera_off() {
    let fake = FakeCameras::default();
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let camera = open(&cameras, 1, hd()).await;
    fake.hold_openings(true);
    let changing = {
        let cameras = cameras.clone();
        tokio::spawn(async move {
            cameras
                .retune(camera, definition(VideoDefinition::P480))
                .await
        })
    };
    let held = async {
        while fake.openings_held() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(WAIT, held).await.unwrap();
    changing.abort();
    assert!(changing.await.is_err());
    fake.hold_openings(false);
    let released = tokio::time::timeout(WAIT, cameras.released());
    released.await.expect("still filming");
    assert!(!fake.is_on(1));
}

/// F471: whatever the camera has, its image goes out in its own proportions,
/// reduced to the definition chosen, never enlarged; and never mirrored: the
/// marks of the pattern read back the right way round.
#[tokio::test]
async fn an_image_is_reduced_never_stretched_nor_mirrored() {
    let size = |width, height| FrameSize::new(width, height).unwrap();
    let tall = vec![size(640, 480), size(1600, 1200)];
    for (formats, full, light) in [
        (tall, size(640, 480), size(480, 360)),
        (vec![size(480, 270)], size(480, 270), size(480, 270)),
    ] {
        let fake = FakeCameras::with_formats(formats);
        let notebook = Arc::new(Notebook::default());
        let chosen = definition(VideoDefinition::P480);
        let (_cameras, _rig) = film(&fake, &notebook, 5, chosen).await;
        until("both versions encoded", || {
            let sizes = notebook.sizes_since(0);
            notebook.open.load(Ordering::Relaxed) == 2 && sizes.len() > 6
        });
        let sizes = notebook.sizes_since(0);
        assert!(sizes.contains(&full) && sizes.contains(&light), "{sizes:?}");
        assert!(sizes.iter().all(|seen| [full, light].contains(seen)));
        assert!(notebook.shots().iter().all(|shot| shot.tag == 5));
    }
}

/// F486: turned off, the webcam releases its camera, and nothing more goes out.
#[tokio::test]
async fn a_webcam_turned_off_releases_its_camera() {
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    let (cameras, mut rig) = film(&fake, &notebook, 1, hd()).await;
    rig.wait_sent(1, 1, &BOTH);
    let Rig { sender, .. } = rig;
    drop(sender);
    tokio::time::timeout(WAIT, cameras.released())
        .await
        .unwrap();
    assert_eq!(fake.lights(), [Light::On(1), Light::Off(1)]);
    until("encoders closed", || {
        notebook.open.load(Ordering::Relaxed) == 0
    });
}
