//! The system's request for fewer animations (F497): "Reduce motion" on
//! macOS, "Animation effects" switched off on Windows. While it stands,
//! the backdrop does not move.

/// How much movement the system asks for, as last read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MotionPreference {
    /// Animations as usual, or a setting that cannot be read.
    #[default]
    Full,
    /// The system asks for fewer animations.
    Reduced,
}

/// Reading of the system's request for fewer animations. It may wait on the
/// system: the engine reads it outside its tasks.
pub trait MotionSetting: Send + Sync {
    /// The setting now; [`MotionPreference::Full`] when the reading fails.
    fn read(&self) -> MotionPreference;
}
