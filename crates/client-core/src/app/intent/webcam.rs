//! Webcam actions (F456, F471, F476).

use disvoice_protocol::WebcamDefinition;

use crate::media::CameraKey;

/// User action on their webcam.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WebcamIntent {
    /// Camera clicked in the launcher: seen there, and nowhere else (F486).
    /// Replaces the previous one. Closing the launcher or showing another tab
    /// releases it; a webcam already on stays on.
    Choose {
        /// Which camera.
        camera: CameraKey,
        /// Definition to send it in.
        definition: WebcamDefinition,
    },
    /// Turns one's webcam off (F476).
    Stop,
}
