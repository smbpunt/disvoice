//! Notifications followed until they are dropped.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};

/// Observers of the default centre; dropped, they are removed from it.
#[derive(Default)]
pub(super) struct Observers(Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>);

// SAFETY: these objects are opaque tokens, given back to the centre and used
// for nothing else; `NSNotificationCenter` can be used from any thread.
unsafe impl Send for Observers {}

impl Observers {
    /// Calls `call` at each notification `name`, of `object` alone if there is
    /// one, on the thread that posts it.
    pub(super) fn add(
        &mut self,
        name: &NSNotificationName,
        object: Option<&AnyObject>,
        call: impl Fn(&NSNotification) + Send + Sync + 'static,
    ) {
        let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: the centre lends a live notification during the call.
            call(unsafe { notification.as_ref() });
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: without a queue, the block runs on the posting thread: what
        // it holds is `Send + Sync`. The centre keeps its own copy.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), object, None, &block)
        };
        self.0.push(observer);
    }
}

impl Drop for Observers {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        for observer in &self.0 {
            // SAFETY: observer returned by this same centre.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
    }
}
