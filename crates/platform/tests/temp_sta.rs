//! TEMPORARY (T174): the same as `com_kept`, with the single-threaded
//! apartment that the main thread of the client holds.
#![cfg(all(windows, feature = "share"))]
#![allow(missing_docs)]

use disvoice_platform::share;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

#[test]
fn with_the_apartment_of_the_interface() {
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: new thread, left in its apartment until the end.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        ready.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(600));
    });
    wait.recv().unwrap();
    for _ in 0..3 {
        let decoder = share::video_decoder().unwrap();
        println!("during: {:?}", share::support());
        drop(decoder);
        println!("after: {:?}", share::support());
    }
}
