//! Sharing right and bitrate ceiling of a share through the configuration,
//! against a real server (F119, F125).

mod common;
mod config_common;
mod support;

use common::Client;
use config_common::{Target, revision, setup};
use disvoice_protocol::{
    ChannelKind, ConfigText, DeletionPolicy, ErrorCode, ServerMessage, SharePolicy, VideoBitrate,
    VideoEvent, VideoLimits,
};
use support::{rejection, wait_for};

/// F119, F125: the sharing right of a voice channel and the bitrate
/// ceiling of a share are set through the configuration, live; a text
/// channel carries no sharing right.
#[tokio::test]
async fn share_right_and_share_bitrate_are_configured() {
    let mut setup = setup().await;
    let (_client, mut member) = setup.member("membre").await;
    let voice = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\nshare = \"admins\"\n";
    let target = Target::new(&setup.admin, voice);
    let text = target.text().as_str().replace(
        "default_bitrate_kbps = 64\n",
        "default_bitrate_kbps = 64\nshare_max_bitrate_kbps = 6000\n",
    );
    let base = revision(&mut setup.chief).await;
    let plan = setup
        .chief
        .plan_config(ConfigText::new(text.clone()).unwrap(), base)
        .await
        .unwrap();
    assert!(
        plan.changes
            .iter()
            .any(|change| change.summary.as_str().contains("partage d'écran")),
        "{:?}",
        plan.changes
    );
    setup
        .chief
        .apply_config(ConfigText::new(text).unwrap(), base, DeletionPolicy::Allow)
        .await
        .unwrap();
    let changed = wait_for(&mut member, |m| {
        matches!(
            m,
            ServerMessage::Video(VideoEvent::VideoLimitsChanged { .. })
        )
    })
    .await;
    let limits = VideoLimits {
        share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
        ..VideoLimits::default()
    };
    assert_eq!(
        changed,
        ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits })
    );
    let config = setup.chief.get_config().await.unwrap();
    assert!(config.toml.as_str().contains("share = \"admins\""));
    assert!(
        config
            .toml
            .as_str()
            .contains("share_max_bitrate_kbps = 6000")
    );
    let newcomer = Client::new()
        .connect(setup.server.local_addr(), "arrivant", None)
        .await
        .unwrap();
    let server = &newcomer.welcome().server;
    assert_eq!(server.video_limits, limits);
    assert!(matches!(
        server.channels[0].kind,
        ChannelKind::Voice {
            share: SharePolicy::Admins,
            ..
        }
    ));

    let refused = Target::new(
        &setup.admin,
        "[[channels]]\nname = \"t\"\ntype = \"text\"\nshare = \"nobody\"\n",
    );
    let base = revision(&mut setup.chief).await;
    let error = setup
        .chief
        .plan_config(refused.text(), base)
        .await
        .map(|_| ());
    assert!(
        matches!(
            rejection(error),
            ErrorCode::InvalidConfig { line: Some(_), .. }
        ),
        "a text channel does not share"
    );
}
