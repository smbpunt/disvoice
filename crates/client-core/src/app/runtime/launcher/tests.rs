//! What the engine reads for the launcher: the sources, on a clock of its own
//! (F452), and the cameras (F453).

use std::sync::Mutex;

use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::media::fake::camera::FakeCameras;
use crate::media::{PickDone, PickRequest, ShareSupport, SourceTitle};

/// Two screens and a window; writes down which ones are drawn.
#[derive(Default)]
struct Notes {
    drawn: Mutex<Vec<u64>>,
}

impl SourcePicker for Notes {
    fn support(&self) -> ShareSupport {
        ShareSupport::Available
    }

    fn sources(&self) -> Option<Vec<SourceOption>> {
        let source = |key, kind| SourceOption {
            key: SourceKey(key),
            kind,
            title: SourceTitle::Window(String::new()),
            process: None,
        };
        let (screen, window) = (ShareSource::Screen, ShareSource::Window);
        Some(vec![
            source(1, screen),
            source(2, screen),
            source(3, window),
        ])
    }

    fn picture(&self, source: SourceKey) -> SourcePicture {
        self.drawn.lock().unwrap().push(source.0);
        SourcePicture::Missing
    }

    fn pick(&self, _request: PickRequest, _done: PickDone) {
        panic!("nothing is opened by a refresh");
    }
}

impl Notes {
    fn take(&self) -> Vec<u64> {
        std::mem::take(&mut self.drawn.lock().unwrap())
    }
}

/// Lists received so far.
fn lists(wakes: &mut UnboundedReceiver<Wake>) -> usize {
    let mut lists = 0;
    while let Ok(wake) = wakes.try_recv() {
        lists += usize::from(matches!(wake, Wake::Launcher(LauncherWake::Listed(..))));
    }
    lists
}

/// F452: at once, then every 3 seconds; only the sources of the tab shown are
/// drawn; nothing any more once the launcher no longer needs it.
#[tokio::test(start_paused = true)]
async fn only_the_sources_shown_are_drawn_every_three_seconds() {
    let (inbox, mut wakes) = mpsc::unbounded_channel();
    let mut driver = LauncherDriver::new(inbox);
    let notes = Arc::new(Notes::default());
    let picker = || Arc::clone(&notes) as Arc<dyn SourcePicker>;
    let later = |seconds| tokio::time::sleep(Duration::from_secs(seconds));
    driver.refresh(picker(), Some(ShareSource::Screen));
    later(1).await;
    assert_eq!((notes.take(), lists(&mut wakes)), (vec![1, 2], 1));
    // Asked again after each event: the refresh in progress goes on.
    driver.refresh(picker(), Some(ShareSource::Screen));
    later(1).await;
    assert_eq!((notes.take(), lists(&mut wakes)), (vec![], 0));
    later(6).await;
    assert_eq!((notes.take(), lists(&mut wakes)), (vec![1, 2, 1, 2], 2));

    driver.refresh(picker(), Some(ShareSource::Window));
    later(1).await;
    assert_eq!((notes.take(), lists(&mut wakes)), (vec![3], 1));
    driver.refresh(picker(), None);
    later(30).await;
    assert_eq!((notes.take(), lists(&mut wakes)), (vec![], 0));
}

/// An answer that was on its way when the tab changed no longer counts.
#[tokio::test]
async fn the_answers_of_the_previous_tab_are_ignored() {
    let (inbox, _wakes) = mpsc::unbounded_channel();
    let mut driver = LauncherDriver::new(inbox);
    let picker = || Arc::new(Notes::default()) as Arc<dyn SourcePicker>;
    driver.refresh(picker(), Some(ShareSource::Screen));
    let turn = driver.turn;
    let listed = || LauncherWake::Listed(turn, None);
    assert!(driver.answer(listed()).is_some());
    driver.refresh(picker(), Some(ShareSource::Window));
    assert!(driver.answer(listed()).is_none());
}

/// F453: a first reading given up before it ran does not keep the system from
/// telling when a camera comes.
#[tokio::test]
async fn a_reading_given_up_still_lets_the_cameras_be_followed() {
    let (inbox, mut wakes) = mpsc::unbounded_channel();
    let mut driver = LauncherDriver::new(inbox);
    let cameras = FakeCameras::with_formats(Vec::new());
    driver.read_cameras(Arc::new(cameras.clone()));
    driver.read_cameras(Arc::new(cameras.clone()));
    let read = wakes.recv().await;
    let Some(Wake::Launcher(LauncherWake::Cameras(turn, ..))) = read else {
        panic!("the cameras are expected");
    };
    assert_eq!(turn, driver.turn);
    cameras.plug(&[1]);
    let told = wakes.try_recv();
    assert!(matches!(
        told,
        Ok(Wake::Launcher(LauncherWake::CamerasChanged))
    ));
}
