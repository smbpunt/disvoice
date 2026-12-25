//! Webcam actions (F456, F471, F476).

use disvoice_protocol::WebcamDefinition;

use crate::media::CameraKey;

/// User action on their webcam.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WebcamIntent {
    /// Camera or definition chosen in the launcher: seen there, and nowhere
    /// else (F486). Replaces the previous choice.
    Choose {
        /// Which camera.
        camera: CameraKey,
        /// Definition to send it in.
        definition: WebcamDefinition,
    },
    /// No camera chosen any more: launcher closed, other tab, or a screen or a
    /// window chosen instead. A webcam already on stays on.
    Dismiss,
    /// "Share": the camera chosen goes to the channel, instead of the one that
    /// was filming.
    Share,
    /// Turns one's webcam off (F476).
    Stop,
}
