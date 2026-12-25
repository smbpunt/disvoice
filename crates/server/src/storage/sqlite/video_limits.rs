//! Limits of the videos, in the row of the settings (F125, F470, F472,
//! F473).

use disvoice_protocol::{
    FrameRate, ShareDefinition, VideoBitrate, VideoDefinition, VideoLimits, WebcamBitrate,
    WebcamDefinition, WebcamsPerChannel,
};
use rusqlite::{Connection, OptionalExtension, params};

use super::decode;
use crate::storage::StoreError;

fn definition_to_sql(definition: VideoDefinition) -> &'static str {
    match definition {
        VideoDefinition::P480 => "480p",
        VideoDefinition::P720 => "720p",
        VideoDefinition::P1080 => "1080p",
        VideoDefinition::P1440 => "1440p",
    }
}

fn definition_from_sql(text: &str) -> Result<VideoDefinition, StoreError> {
    match text {
        "480p" => Ok(VideoDefinition::P480),
        "720p" => Ok(VideoDefinition::P720),
        "1080p" => Ok(VideoDefinition::P1080),
        "1440p" => Ok(VideoDefinition::P1440),
        other => Err(StoreError::Corrupt(format!(
            "unknown video definition: {other}"
        ))),
    }
}

/// Limits stored; `None` on a database without settings yet.
pub(super) fn read(connection: &Connection) -> Result<Option<VideoLimits>, StoreError> {
    let row: Option<([String; 2], [u32; 4])> = connection
        .query_row(
            "SELECT share_max_definition, webcam_max_definition, share_max_frame_rate,
                    share_max_bitrate_kbps, webcam_max_bitrate_kbps, webcams_per_channel
             FROM settings WHERE id = 1",
            [],
            |row| {
                Ok((
                    [row.get(0)?, row.get(1)?],
                    [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
                ))
            },
        )
        .optional()?;
    row.map(
        |([share, webcam], [frame_rate, share_kbps, webcam_kbps, webcams])| {
            Ok(VideoLimits {
                share_definition: decode(ShareDefinition::new(definition_from_sql(&share)?))?,
                share_frame_rate: decode(FrameRate::from_fps(frame_rate))?,
                share_bitrate: decode(VideoBitrate::from_kbps(share_kbps))?,
                webcam_definition: decode(WebcamDefinition::new(definition_from_sql(&webcam)?))?,
                webcam_bitrate: decode(WebcamBitrate::new(webcam_kbps.into()))?,
                webcams_per_channel: decode(WebcamsPerChannel::new(webcams.into()))?,
            })
        },
    )
    .transpose()
}

/// Stores the limits, all at once.
pub(super) fn write(connection: &Connection, limits: VideoLimits) -> Result<(), StoreError> {
    connection.execute(
        "UPDATE settings SET share_max_definition = ?1, webcam_max_definition = ?2,
                share_max_frame_rate = ?3, share_max_bitrate_kbps = ?4,
                webcam_max_bitrate_kbps = ?5, webcams_per_channel = ?6
         WHERE id = 1",
        params![
            definition_to_sql(limits.share_definition.get()),
            definition_to_sql(limits.webcam_definition.get()),
            limits.share_frame_rate.fps(),
            limits.share_bitrate.kbps(),
            decode(i64::try_from(limits.webcam_bitrate.get()))?,
            decode(i64::try_from(limits.webcams_per_channel.get()))?
        ],
    )?;
    Ok(())
}
