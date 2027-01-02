//! Groups of settings as a request changes them (F624): a field left out of
//! the request stays as it is. A client older than the server, or one that
//! read a value it did not know, never writes over what it did not touch.

use serde::ser::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::messages::link_preview::LinkPreviewSettings;
use crate::types::files::MaxFileSize;
use crate::types::preview_host::PreviewDomains;
use crate::types::profile::FeatureState;
use crate::types::share::VideoBitrate;
use crate::types::storage::{AlertPercent, QuotaBytes, StorageLimits};
use crate::types::video::{
    FrameRate, ShareDefinition, VideoLimits, WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};

/// What a request does to one setting. In JSON, a setting left alone has no
/// field: `null` is a value like the others, refused where the setting has no
/// such value.
///
/// The field that holds it has `#[serde(default, skip_serializing_if =
/// "Edit::is_unchanged")]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Edit<T> {
    /// It stays as it is.
    #[default]
    Unchanged,
    /// Its new value.
    To(T),
}

impl<T> Edit<T> {
    /// Does the setting stay as it is?
    pub fn is_unchanged(&self) -> bool {
        match self {
            Edit::Unchanged => true,
            Edit::To(_) => false,
        }
    }

    /// The setting after the request, `current` before it.
    pub fn applied_to(self, current: T) -> T {
        match self {
            Edit::Unchanged => current,
            Edit::To(value) => value,
        }
    }
}

impl<T: Serialize> Serialize for Edit<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Edit::Unchanged => Err(S::Error::custom("an unchanged setting has no field")),
            Edit::To(value) => value.serialize(serializer),
        }
    }
}

/// Only a field that is there is read: whatever it holds is the new value.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Edit<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Edit::To)
    }
}

/// `set_storage_limits`: changes of [`StorageLimits`] (F259, F267).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageLimitsEdit {
    /// Maximum size of a file.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub max_file_bytes: Edit<MaxFileSize>,
    /// Total quota of the server; `null`: none.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub total_quota_bytes: Edit<Option<QuotaBytes>>,
    /// Quota of each member, admins excepted; `null`: none.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub member_quota_bytes: Edit<Option<QuotaBytes>>,
    /// Threshold of the storage alert.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub alert_percent: Edit<AlertPercent>,
}

impl StorageLimitsEdit {
    /// The limits after the request, `current` before it.
    pub fn applied_to(self, current: StorageLimits) -> StorageLimits {
        let Self {
            max_file_bytes,
            total_quota_bytes,
            member_quota_bytes,
            alert_percent,
        } = self;
        StorageLimits {
            max_file_bytes: max_file_bytes.applied_to(current.max_file_bytes),
            total_quota_bytes: total_quota_bytes.applied_to(current.total_quota_bytes),
            member_quota_bytes: member_quota_bytes.applied_to(current.member_quota_bytes),
            alert_percent: alert_percent.applied_to(current.alert_percent),
        }
    }
}

/// Every limit at once.
impl From<StorageLimits> for StorageLimitsEdit {
    fn from(limits: StorageLimits) -> Self {
        let StorageLimits {
            max_file_bytes,
            total_quota_bytes,
            member_quota_bytes,
            alert_percent,
        } = limits;
        Self {
            max_file_bytes: Edit::To(max_file_bytes),
            total_quota_bytes: Edit::To(total_quota_bytes),
            member_quota_bytes: Edit::To(member_quota_bytes),
            alert_percent: Edit::To(alert_percent),
        }
    }
}

/// `limits` of `set_video_limits`: changes of [`VideoLimits`] (F470, F472,
/// F473).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoLimitsEdit {
    /// Largest definition of a share.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub share_definition: Edit<ShareDefinition>,
    /// Highest frame rate of a share.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub share_frame_rate: Edit<FrameRate>,
    /// Maximum bitrate of a share.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub share_bitrate: Edit<VideoBitrate>,
    /// Largest definition of a webcam.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub webcam_definition: Edit<WebcamDefinition>,
    /// Maximum bitrate of a webcam.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub webcam_bitrate: Edit<WebcamBitrate>,
    /// Maximum number of webcams in a channel.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub webcams_per_channel: Edit<WebcamsPerChannel>,
}

impl VideoLimitsEdit {
    /// The limits after the request, `current` before it.
    pub fn applied_to(self, current: VideoLimits) -> VideoLimits {
        let Self {
            share_definition,
            share_frame_rate,
            share_bitrate,
            webcam_definition,
            webcam_bitrate,
            webcams_per_channel,
        } = self;
        VideoLimits {
            share_definition: share_definition.applied_to(current.share_definition),
            share_frame_rate: share_frame_rate.applied_to(current.share_frame_rate),
            share_bitrate: share_bitrate.applied_to(current.share_bitrate),
            webcam_definition: webcam_definition.applied_to(current.webcam_definition),
            webcam_bitrate: webcam_bitrate.applied_to(current.webcam_bitrate),
            webcams_per_channel: webcams_per_channel.applied_to(current.webcams_per_channel),
        }
    }
}

/// Every limit at once.
impl From<VideoLimits> for VideoLimitsEdit {
    fn from(limits: VideoLimits) -> Self {
        let VideoLimits {
            share_definition,
            share_frame_rate,
            share_bitrate,
            webcam_definition,
            webcam_bitrate,
            webcams_per_channel,
        } = limits;
        Self {
            share_definition: Edit::To(share_definition),
            share_frame_rate: Edit::To(share_frame_rate),
            share_bitrate: Edit::To(share_bitrate),
            webcam_definition: Edit::To(webcam_definition),
            webcam_bitrate: Edit::To(webcam_bitrate),
            webcams_per_channel: Edit::To(webcams_per_channel),
        }
    }
}

/// `set_link_preview_settings`: changes of [`LinkPreviewSettings`] (F398). A
/// list of domains is one setting: it is replaced whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkPreviewSettingsEdit {
    /// Previews enabled or not (F399).
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub state: Edit<FeatureState>,
    /// Non-empty: only the links of these domains have a preview.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub allowed_domains: Edit<PreviewDomains>,
    /// The links of these domains never have a preview.
    #[serde(skip_serializing_if = "Edit::is_unchanged")]
    pub blocked_domains: Edit<PreviewDomains>,
}

impl LinkPreviewSettingsEdit {
    /// The settings after the request, `current` before it.
    pub fn applied_to(self, current: LinkPreviewSettings) -> LinkPreviewSettings {
        let Self {
            state,
            allowed_domains,
            blocked_domains,
        } = self;
        LinkPreviewSettings {
            state: state.applied_to(current.state),
            allowed_domains: allowed_domains.applied_to(current.allowed_domains),
            blocked_domains: blocked_domains.applied_to(current.blocked_domains),
        }
    }
}

/// Every setting at once.
impl From<LinkPreviewSettings> for LinkPreviewSettingsEdit {
    fn from(settings: LinkPreviewSettings) -> Self {
        let LinkPreviewSettings {
            state,
            allowed_domains,
            blocked_domains,
        } = settings;
        Self {
            state: Edit::To(state),
            allowed_domains: Edit::To(allowed_domains),
            blocked_domains: Edit::To(blocked_domains),
        }
    }
}

#[cfg(test)]
mod tests;
