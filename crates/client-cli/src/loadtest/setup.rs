//! Load test channels: an admin creates the missing « charge-1… » channels;
//! without admin rights, the test takes the first existing voice channels
//! (initial channels of the configuration file).

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerState, connect,
};
use disvoice_protocol::{
    AdminToken, Bitrate, ChannelId, ChannelName, ChannelType, Role, VideoDefinition, VideoLimits,
};

use super::{LoadtestArgs, args::VideoArgs};

/// Definitions of the synthetic videos (`sharing`): 1080p and 720p.
const SHARE_DEFINITION: VideoDefinition = VideoDefinition::P1080;
const WEBCAM_DEFINITION: VideoDefinition = VideoDefinition::P720;

/// Voice channel of the test.
#[derive(Debug, Clone, Copy)]
pub(super) struct TestChannel {
    pub(super) id: ChannelId,
    pub(super) bitrate: Bitrate,
}

/// Connects as admin, prepares the channels, then disconnects (so as not to
/// take one of the maximum user slots).
pub(super) async fn prepare_channels(
    request: &ConnectRequest,
    identity: &Identity,
    known: &mut KnownServers,
    args: &LoadtestArgs,
) -> anyhow::Result<Vec<TestChannel>> {
    let mut connection = connect(request, identity, known)
        .await
        .map_err(|error| crate::explain(error, &request.address))?;
    if let Some(token) = &args.admin_token {
        let token = AdminToken::from_hex(token).context("invalid admin token")?;
        connection
            .redeem_admin_token(token)
            .await
            .context("admin token rejected")?;
    }
    let mut state = ServerState::from_welcome(connection.welcome());
    check_limits(&state.video_limits(), &args.video)?;
    let channels = if connection.welcome().role == Role::Admin {
        create_missing(&mut connection, &mut state, args.channels).await?
    } else {
        existing_voice_channels(&state, args.channels)?
    };
    connection.close().await?;
    Ok(channels)
}

/// The server would refuse webcams beyond its number, and cut what goes beyond
/// its other limits: that would measure its limits, not its load.
fn check_limits(limits: &VideoLimits, video: &VideoArgs) -> anyhow::Result<()> {
    let webcams = video.webcams.unwrap_or(0) as u64;
    if webcams > limits.webcams_per_channel.get() {
        bail!(
            "the server takes {} webcams per channel: raise `webcams_per_channel` in its configuration",
            limits.webcams_per_channel.get()
        );
    }
    let (films, shares) = (webcams > 0, video.any() && video.shares() > 0);
    let webcam_kbps = u64::from(video.webcam_kbps);
    let crossed = [
        (
            films && webcam_kbps > limits.webcam_bitrate.get(),
            "webcam_max_bitrate_kbps",
        ),
        (
            films && limits.webcam_definition.get() < WEBCAM_DEFINITION,
            "webcam_max_definition",
        ),
        (
            shares && video.share_kbps > limits.share_bitrate.kbps(),
            "share_max_bitrate_kbps",
        ),
        (
            shares && limits.share_definition.get() < SHARE_DEFINITION,
            "share_max_definition",
        ),
        (
            shares && video.share_fps > limits.share_frame_rate.fps(),
            "share_max_frame_rate",
        ),
    ];
    if let Some((_, key)) = crossed.iter().find(|(crossed, _)| *crossed) {
        bail!("the videos of the test go beyond `{key}` of the server");
    }
    Ok(())
}

/// Name of channel number `index` (starting at 1).
fn channel_name(index: usize) -> anyhow::Result<ChannelName> {
    Ok(ChannelName::new(format!("charge-{index}"))?)
}

/// Creates the missing « charge-k » channels and waits for them to appear.
async fn create_missing(
    connection: &mut Connection,
    state: &mut ServerState,
    count: usize,
) -> anyhow::Result<Vec<TestChannel>> {
    let names = (1..=count)
        .map(channel_name)
        .collect::<anyhow::Result<Vec<_>>>()?;
    for name in &names {
        if find(state, name).is_none() {
            connection
                .create_channel(None, name.clone(), ChannelType::Voice)
                .await
                .with_context(|| format!("creating channel {name}"))?;
        }
    }
    while names.iter().any(|name| find(state, name).is_none()) {
        let message = connection.next_message().await?;
        state.apply(&message);
    }
    names
        .iter()
        .map(|name| find(state, name).context("channel vanished"))
        .collect()
}

fn find(state: &ServerState, name: &ChannelName) -> Option<TestChannel> {
    let channel = state
        .channels()
        .iter()
        .find(|channel| channel.name == *name)?;
    let bitrate = state.channel_bitrate(channel.id)?;
    Some(TestChannel {
        id: channel.id,
        bitrate,
    })
}

/// Without admin rights: the first `count` voice channels of the server.
fn existing_voice_channels(state: &ServerState, count: usize) -> anyhow::Result<Vec<TestChannel>> {
    let channels: Vec<TestChannel> = state
        .channels()
        .iter()
        .filter_map(|channel| {
            let bitrate = state.channel_bitrate(channel.id)?;
            Some(TestChannel {
                id: channel.id,
                bitrate,
            })
        })
        .take(count)
        .collect();
    if channels.len() < count {
        bail!(
            "{count} voice channels requested, {} on the server: put the key from \
             `disvoice-cli identity show` in `admins`, or pass --admin-token",
            channels.len()
        );
    }
    Ok(channels)
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use disvoice_protocol::{FrameRate, ShareDefinition, WebcamBitrate, WebcamDefinition};

    use super::*;

    #[derive(Debug, Parser)]
    struct Line {
        #[command(flatten)]
        args: LoadtestArgs,
    }

    #[test]
    fn a_limit_that_would_cut_the_videos_is_named() {
        let refused = |line: &str, limits: VideoLimits| {
            let words = ["loadtest", "host:1"].into_iter();
            let args = Line::parse_from(words.chain(line.split_whitespace())).args;
            check_limits(&limits, &args.video).map_err(|error| error.to_string())
        };
        let usual = VideoLimits::default();
        let small_webcams = VideoLimits {
            webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
            ..usual
        };
        let small_shares = VideoLimits {
            share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
            ..usual
        };
        let calm_shares = VideoLimits {
            share_frame_rate: FrameRate::Fps30,
            ..usual
        };
        let thin_webcams = VideoLimits {
            webcam_bitrate: WebcamBitrate::new(500).unwrap(),
            ..usual
        };
        let both = "--webcams 8 --shares 3";
        for (line, limits, key) in [
            ("--webcams 9", usual, "webcams_per_channel"),
            (both, small_webcams, "webcam_max_definition"),
            (both, small_shares, "share_max_definition"),
            (both, thin_webcams, "webcam_max_bitrate_kbps"),
            (
                "--screen --share-kbps 9000",
                usual,
                "share_max_bitrate_kbps",
            ),
            (
                "--screen --share-fps 60",
                calm_shares,
                "share_max_frame_rate",
            ),
        ] {
            let error = refused(line, limits).unwrap_err();
            assert!(error.contains(&format!("`{key}`")), "{line}: {error}");
        }
        assert_eq!(refused(both, usual), Ok(()));
        // What is not sent is not limited.
        assert_eq!(refused("--screen", small_webcams), Ok(()));
        assert_eq!(refused("--webcams 8", small_shares), Ok(()));
    }
}
