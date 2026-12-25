//! The libraries of WinRT stay loaded between two uses, whatever the threads of
//! the codecs do in between. Alone in its program: any other user of COM would
//! hide the fault.

#![cfg(all(windows, feature = "share"))]

use disvoice_platform::share;

/// F129: asked for while a codec runs, then after its end. The first answer is
/// remembered by the `windows` crate as an address in `GraphicsCapture.dll`,
/// which COM used to unload with the thread of the codec.
#[test]
fn sharing_can_be_asked_for_after_the_end_of_a_codec() {
    for _ in 0..3 {
        let decoder = share::video_decoder().unwrap();
        let during = share::support();
        drop(decoder);
        assert_eq!(share::support(), during);
    }
}
