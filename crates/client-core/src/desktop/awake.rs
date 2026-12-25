//! The screen kept on while a watched share is in sight (F489).

/// Request to the system not to put the screen to sleep for lack of keyboard
/// and mouse. The settings of the system do not change, and the request ends
/// with the process at the latest. Both calls may wait on the system: the
/// engine makes them outside its tasks, one at a time.
pub trait ScreenAwake: Send + Sync {
    /// Asks that the screen stay on, until [`Self::release`]. A refusal is
    /// logged: the screen then sleeps as usual.
    fn hold(&self);

    /// Gives the request back: the screen sleeps as the system is set to.
    fn release(&self);
}
