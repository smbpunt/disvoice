//! Videos in the admin menu: right to turn on one's webcam in a channel
//! (F469), and limits of the "Server" tab (F470, F472, F473, F475), as the
//! server last told them. A value set in the configuration file that a list
//! does not offer is shown as it is.

use disvoice_protocol::{
    ChannelId, FrameRate, MAX_WEBCAMS_PER_CHANNEL, ShareDefinition, SharePolicy, VideoBitrate,
    VideoDefinition, VideoLimits, WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};

use super::SelectView;
use super::admin::POLICIES;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminServerIntent, Intent, SelectId, VideoLimit,
};
use crate::app::model::AppModel;
use crate::i18n::AdminLabel;
use crate::state::ServerState;

/// Bitrates offered for a share, in kbit/s, over the whole range of the
/// protocol.
const SHARE_BITRATES: [u32; 10] = [
    1_000, 2_000, 3_000, 4_000, 6_000, 8_000, 10_000, 12_000, 15_000, 20_000,
];

/// Bitrates offered for a webcam, in kbit/s, over the whole range of the
/// protocol.
const WEBCAM_BITRATES: [u64; 9] = [500, 800, 1_000, 1_500, 2_000, 3_000, 4_000, 5_000, 6_000];

/// Limits of the videos in the "Server" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoLimitsView {
    /// The shares, then the webcams.
    pub groups: [LimitGroupView; 2],
}

/// Limits of one kind of video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitGroupView {
    /// Kind of video.
    pub title: String,
    /// Its limits.
    pub selects: Vec<SelectView>,
}

pub(super) fn limits(model: &AppModel, state: &ServerState) -> VideoLimitsView {
    let limits = state.video_limits();
    let title = |label: AdminLabel| label.text(model.lang()).to_owned();
    VideoLimitsView {
        groups: [
            LimitGroupView {
                title: title(AdminLabel::ShareLimits),
                selects: share_selects(model, &limits),
            },
            LimitGroupView {
                title: title(AdminLabel::WebcamLimits),
                selects: webcam_selects(model, &limits),
            },
        ],
    }
}

fn share_selects(model: &AppModel, limits: &VideoLimits) -> Vec<SelectView> {
    let lang = model.lang();
    let definitions = [
        VideoDefinition::P720,
        VideoDefinition::P1080,
        VideoDefinition::P1440,
    ];
    let definition = model.select(
        SelectId::new("limit-share-definition"),
        AdminLabel::MaxDefinition.text(lang),
        &limits.share_definition,
        definitions
            .into_iter()
            .filter_map(|definition| ShareDefinition::new(definition).ok()),
        |value| AdminLabel::Definition(value.get()).text(lang).to_owned(),
        |value| set(VideoLimit::ShareDefinition(value)),
    );
    let rate = model.select(
        SelectId::new("limit-share-frame-rate"),
        AdminLabel::MaxFrameRate.text(lang),
        &limits.share_frame_rate,
        [FrameRate::Fps30, FrameRate::Fps60],
        |value| AdminLabel::FrameRate(*value).text(lang).to_owned(),
        |value| set(VideoLimit::ShareFrameRate(value)),
    );
    let bitrate = model.select(
        SelectId::new("limit-share-bitrate"),
        AdminLabel::MaxBitrate.text(lang),
        &limits.share_bitrate,
        SHARE_BITRATES
            .into_iter()
            .filter_map(|kbps| VideoBitrate::from_kbps(kbps).ok()),
        |value| format!("{} kbit/s", value.kbps()),
        |value| set(VideoLimit::ShareBitrate(value)),
    );
    vec![definition, rate, bitrate]
}

fn webcam_selects(model: &AppModel, limits: &VideoLimits) -> Vec<SelectView> {
    let lang = model.lang();
    let definition = model.select(
        SelectId::new("limit-webcam-definition"),
        AdminLabel::MaxDefinition.text(lang),
        &limits.webcam_definition,
        WebcamDefinition::ALL,
        |value| AdminLabel::Definition(value.get()).text(lang).to_owned(),
        |value| set(VideoLimit::WebcamDefinition(value)),
    );
    let bitrate = model.select(
        SelectId::new("limit-webcam-bitrate"),
        AdminLabel::MaxBitrate.text(lang),
        &limits.webcam_bitrate,
        WEBCAM_BITRATES
            .into_iter()
            .filter_map(|kbps| WebcamBitrate::new(kbps).ok()),
        |value| format!("{value} kbit/s"),
        |value| set(VideoLimit::WebcamBitrate(value)),
    );
    let count = model.select(
        SelectId::new("limit-webcams-per-channel"),
        AdminLabel::WebcamsPerChannel.text(lang),
        &limits.webcams_per_channel,
        (1..=MAX_WEBCAMS_PER_CHANNEL as u64).filter_map(|count| WebcamsPerChannel::new(count).ok()),
        ToString::to_string,
        |value| set(VideoLimit::WebcamsPerChannel(value)),
    );
    vec![definition, bitrate, count]
}

fn set(limit: VideoLimit) -> Intent {
    Intent::Admin(AdminIntent::Server(AdminServerIntent::SetVideoLimit(limit)))
}

/// Right to turn on one's webcam in this voice channel (F469).
pub(super) fn channel_webcam(
    model: &AppModel,
    channel: ChannelId,
    policy: SharePolicy,
) -> SelectView {
    let lang = model.lang();
    model.select(
        SelectId::new(format!("channel-webcam-{channel}")),
        AdminLabel::WebcamRight.text(lang),
        &policy,
        POLICIES,
        |policy| AdminLabel::SharePolicy(*policy).text(lang).to_owned(),
        |policy| {
            Intent::Admin(AdminIntent::Channels(AdminChannelIntent::SetChannelWebcam(
                channel, policy,
            )))
        },
    )
}
