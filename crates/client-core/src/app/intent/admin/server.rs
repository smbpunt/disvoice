//! Actions of the "Server" tab of the admin menu (F438, F470, F472, F473,
//! F475, F542).

use disvoice_protocol::{
    FeatureState, FrameRate, PriorityAttenuation, ShareDefinition, VideoBitrate, WebcamBitrate,
    WebcamDefinition, WebcamsPerChannel,
};

/// One limit of the videos of the server, at its new value (F470, F472,
/// F473, F475).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoLimit {
    /// Largest definition of a share.
    ShareDefinition(ShareDefinition),
    /// Highest frame rate of a share.
    ShareFrameRate(FrameRate),
    /// Maximum bitrate of a share.
    ShareBitrate(VideoBitrate),
    /// Maximum number of webcams in a channel.
    WebcamsPerChannel(WebcamsPerChannel),
    /// Largest definition of a webcam.
    WebcamDefinition(WebcamDefinition),
    /// Maximum bitrate of a webcam.
    WebcamBitrate(WebcamBitrate),
}

/// Action of the "Server" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminServerIntent {
    /// Renames the server with [`Field::ServerName`].
    RenameServer,
    /// Protects the server with the password of [`Field::ServerPassword`].
    SetPassword,
    /// Makes the server public (without a password).
    MakePublic,
    /// Attenuation of the priority speaker (F438).
    SetAttenuation(PriorityAttenuation),
    /// Switches music and videos on or off for the whole server (F542).
    SetPlaybackEnabled(FeatureState),
    /// Changes one limit of the videos, the others unchanged (F475).
    SetVideoLimit(VideoLimit),
}
