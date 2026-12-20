//! Notifications of the system (F341, F345 to F348): the client asks the
//! system's leave once, shows silent notifications, and learns a click on
//! one of them. What a notification says and when one shows are decided
//! by the model; the system only shows it.

/// Whether the system lets the client notify (F348).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Authorization {
    /// Not read yet.
    #[default]
    Unknown,
    /// Never asked: the client asks at its first launch.
    Undetermined,
    /// Granted.
    Granted,
    /// Refused, or turned off in the system's settings.
    Denied,
    /// The system offers no notification to this client (F129 extended).
    Unavailable,
}

/// A notification, worded already (F345).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemNotification {
    /// Opaque key given back with a click on it.
    pub key: String,
    /// The author.
    pub title: String,
    /// The place: « {serveur} · #{canal} », « {serveur} · {groupe} » or
    /// « {serveur} · message privé ».
    pub subtitle: String,
    /// The preview, or « Nouveau message ».
    pub body: String,
    /// Notifications of one place, grouped by the system where it can.
    pub group: String,
}

/// What the system tells the client, on its own thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifierEvent {
    /// The authorization as last read.
    Authorization(Authorization),
    /// A click on the notification of this key (F346).
    Clicked(String),
}

/// Where the system sends what it tells: called on the system's own
/// thread, it must only pass the event on.
pub type NotifierEvents = Box<dyn Fn(NotifierEvent) + Send + Sync>;

/// The notifications of this system. Its events go to the
/// [`NotifierEvents`] given when it was made. No call waits on the system.
pub trait Notifier: Send {
    /// Reads the authorization, and asks for it first if `ask` and the
    /// system was never asked (F348); the answer comes as
    /// [`NotifierEvent::Authorization`].
    fn authorize(&mut self, ask: bool);

    /// Shows this notification, without sound (F347).
    fn show(&mut self, notification: &SystemNotification);

    /// Opens the page of the system's settings about notifications
    /// (F348).
    fn open_settings(&mut self);
}
