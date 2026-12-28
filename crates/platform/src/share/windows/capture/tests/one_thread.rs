//! The source stays on the thread of its capture (F558): Windows 10 refuses
//! the others, and newer versions, the one of the CI included, say nothing.

use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::media::{
    MediaError, PreparedShare, ShareInputs, ShareQuality, SourceEnd, VideoCodecs, VideoDecoder,
    VideoEncoder,
};
use disvoice_protocol::ShareSource;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
};

use super::super::super::com::ComApartment;
use super::super::super::gpu::Gpu;
use super::super::super::test_window::{Mood, TestWindow};
use super::super::session::{Capture, agile_device, open};
use super::super::stop::{StopReason, stop_order};
use super::super::watched::Watched;
use super::super::{WindowsScreen, is_supported};
use super::{AT_MOST, target};

/// Answered twice, hence ambiguous, for a type that can leave its thread.
trait Stays<Reason> {
    fn stays() {}
}

struct CanLeave;

impl<T> Stays<()> for T {}
impl<T: Send> Stays<CanLeave> for T {}

/// F558: every operation on the source is made by its thread. Its item is
/// private to `watched.rs`, and neither the source nor its session can go to
/// another thread: this test no longer compiles if one of them can.
#[test]
fn the_source_and_its_session_cannot_leave_their_thread() {
    <Watched as Stays<_>>::stays();
    <Capture as Stays<_>>::stays();
}

/// Direct3D device without a graphics card: enough to receive images, not to
/// convert them.
fn software_gpu() -> Gpu {
    let (mut device, mut context) = (None, None);
    // SAFETY: creation of the software device of the system; the outputs are
    // live locals.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .unwrap();
    Gpu {
        device: device.unwrap(),
        context: context.unwrap(),
    }
}

/// F558, F555: created, read, started and released by one thread, on a real
/// window, twice in a row; its end is still said while it is captured.
#[test]
fn a_source_is_captured_by_the_thread_that_created_it() {
    if !is_supported() {
        eprintln!("SKIPPED: no Windows.Graphics.Capture here");
        return;
    }
    let _com = ComApartment::multithreaded().unwrap();
    for _ in 0..2 {
        let window = TestWindow::open(Mood::Alive);
        let (stop, stopped) = stop_order().unwrap();
        let source = Watched::new(&target(&window), stop).unwrap();
        let size = source.size().unwrap();
        assert!(size.Width > 0 && size.Height > 0, "{size:?}");
        let device = agile_device(&software_gpu()).unwrap();
        let (pool, session) = open(&source, &device, size).unwrap();
        session.StartCapture().unwrap();
        assert_eq!(stopped.wait(Duration::from_millis(500)), None);
        let image = pool.TryGetNextFrame().is_ok();
        eprintln!("captured without a graphics card, image: {image}");
        drop(window);
        assert_eq!(stopped.wait(AT_MOST), Some(StopReason::SourceClosed));
        session.Close().unwrap();
        pool.Close().unwrap();
    }
}

/// No codec: nothing is encoded before "Share".
struct NoCodec;

impl VideoCodecs for NoCodec {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Err(MediaError::Stopped)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Err(MediaError::Stopped)
    }
}

/// F558: the whole path of the launcher, from the choice of a window to its
/// closing. Without a graphics card, the source is still read before the
/// capture gives up.
#[test]
fn a_window_is_captured_as_the_launcher_does() {
    let window = TestWindow::open(Mood::Alive);
    let inputs = ShareInputs {
        screen: Box::new(WindowsScreen::new(target(&window), ShareSource::Window)),
        audio: None,
        codecs: Arc::new(NoCodec),
        quality: ShareQuality::default(),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        let share = match PreparedShare::start(inputs).await {
            Ok(share) => share,
            Err(error) => {
                let said = error.to_string();
                assert!(!said.contains("0x8001010E"), "wrong thread: {said}");
                assert!(!said.contains("source size"), "{said}");
                eprintln!("SKIPPED: no capture here: {said}");
                return;
            }
        };
        tokio::time::sleep(Duration::from_millis(500)).await;
        eprintln!("image: {}", share.preview().borrow().is_some());
        let mut ended = share.ended();
        assert_eq!(*ended.borrow(), None, "still open");
        drop(window);
        let end = tokio::time::timeout(AT_MOST, ended.wait_for(Option::is_some));
        assert_eq!(*end.await.unwrap().unwrap(), Some(SourceEnd::Closed));
    });
}
