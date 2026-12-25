//! Limits of the server lowered, then raised, while a share or a webcam goes
//! out (F472, F473): both versions follow from the next image on, and nothing
//! stops nor opens again.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    FrameRate, ShareDefinition, VideoDefinition, VideoLimits, WebcamBitrate, WebcamDefinition,
};

use super::rig::{FULL, Hand, LIGHT, Notebook, Rig, prepare, until};
use super::webcam::{definition, film};
use crate::media::fake::camera::{FakeCameras, Light};
use crate::media::{Delivery, EncoderTarget, FrameSize};

fn lowered() -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
        share_frame_rate: FrameRate::Fps30,
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        webcam_bitrate: WebcamBitrate::new(500).unwrap(),
        ..VideoLimits::default()
    }
}

/// Waits until an image of this size is encoded after the `from`th one.
fn encoded_in(notebook: &Notebook, from: usize, size: FrameSize) {
    until("an image of the size asked for", || {
        notebook.sizes_since(from).contains(&size)
    });
}

fn last_target(notebook: &Notebook, frame_rate: u32) -> Option<EncoderTarget> {
    let targets = notebook.targets.lock().unwrap();
    let mut mine = targets.iter().rev();
    mine.find(|target| target.frame_rate == frame_rate).copied()
}

/// F471, F473: the webcam goes out smaller and lighter at once, then as
/// before, from a camera opened once.
#[tokio::test]
async fn a_webcam_follows_the_limits_without_stopping() {
    let (fake, notebook) = (FakeCameras::default(), Arc::new(Notebook::default()));
    let chosen = definition(VideoDefinition::P720);
    let (_cameras, mut rig) = film(&fake, &notebook, 1, chosen).await;
    rig.wait_sent(1, 2, &[FULL, LIGHT]);
    assert_eq!(last_target(&notebook, 30).unwrap().bitrate_kbps, 1_500);

    let [high, low] = [VideoDefinition::P720, VideoDefinition::P480].map(FrameSize::of);
    let low = high.fit_within(low);
    let before = notebook.shots().len();
    rig.sender.set_limits(lowered());
    encoded_in(&notebook, before, low);
    let sizes = notebook.sizes_since(before);
    let since = sizes.iter().skip_while(|size| **size != low);
    assert!(since.clone().all(|size| *size != high), "{sizes:?}");
    let light = notebook.shots().len();
    // F471: the light version keeps going, in its own size.
    encoded_in(&notebook, light, FrameSize::new(640, 360).unwrap());
    let target = last_target(&notebook, 30).unwrap();
    assert!(target.bitrate_kbps <= 500, "{target:?}");

    let before = notebook.shots().len();
    rig.sender.set_limits(VideoLimits::default());
    encoded_in(&notebook, before, high);
    assert_eq!(fake.lights(), [Light::On(1)], "same capture all along");
}

/// F472: same for a share.
#[tokio::test]
async fn a_share_follows_the_limits_without_stopping() {
    let full_hd = FrameSize::of(VideoDefinition::P1080);
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    let push = |index| {
        let image = crate::media::fake::pattern(full_hd, 1, index);
        assert_eq!(window.sink().push(image), Delivery::Queued);
    };
    push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    encoded_in(&notebook, 0, full_hd);

    let before = notebook.shots().len();
    rig.sender.set_limits(lowered());
    push(2);
    encoded_in(&notebook, before, FrameSize::of(VideoDefinition::P720));
    let before = notebook.shots().len();
    rig.sender.set_limits(VideoLimits::default());
    push(3);
    encoded_in(&notebook, before, full_hd);
    assert_eq!(window.requests().len(), 1, "same capture all along");
}
