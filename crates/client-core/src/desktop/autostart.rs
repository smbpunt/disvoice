//! Launch at session start (F355): a registration kept by the system,
//! read back each time, never a setting kept by the client (A4).

/// How this run of the client was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LaunchOrigin {
    /// By the user (Finder, Start menu, terminal...).
    User,
    /// By the session, at login, through the registration of [`Autostart`].
    Session,
}

/// Reading or changing the registration failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AutostartError {
    /// No launch at session start on this system, or for this copy of the
    /// client (outside an application bundle on macOS).
    #[error("launch at session start not supported here")]
    Unavailable,
    /// The system refused.
    #[error("launch at session start: {0}")]
    System(String),
}

/// The registration of the client for the launch at session start. Its
/// calls may wait on the system: the engine makes them outside its tasks.
pub trait Autostart: Send + Sync {
    /// Whether this system, for this copy of the client, can launch it at
    /// session start (F129 extended): without it, the setting is greyed.
    fn available(&self) -> bool;

    /// Whether the client is registered now, as the system says.
    fn enabled(&self) -> Result<bool, AutostartError>;

    /// Registers the client (`true`) or removes it (`false`).
    fn set(&self, on: bool) -> Result<(), AutostartError>;
}
