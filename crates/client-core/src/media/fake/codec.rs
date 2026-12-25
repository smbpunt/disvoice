//! Test H.264 codec: OpenH264 built from source, test dependency only.

use std::time::Duration;

use openh264::OpenH264API;
use openh264::decoder::Decoder;
use openh264::encoder::{
    BitRate, Encoder, EncoderConfig, FrameRate, FrameType, RateControlMode, UsageType,
};
use openh264::formats::{YUVSlices, YUVSource};

use crate::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, VideoDecoder,
    VideoEncoder, VideoFrame,
};

/// Test H.264 encoder (OpenH264), without B-frames.
pub(crate) struct OpenH264Encoder {
    encoder: Option<Encoder>,
    target: EncoderTarget,
    planes: Vec<u8>,
}

impl Default for OpenH264Encoder {
    fn default() -> Self {
        Self {
            encoder: None,
            target: EncoderTarget {
                bitrate_kbps: 4_000,
                max_bitrate_kbps: 6_000,
                frame_rate: 30,
            },
            planes: Vec::new(),
        }
    }
}

impl OpenH264Encoder {
    fn encoder(&mut self) -> Result<&mut Encoder, MediaError> {
        if self.encoder.is_none() {
            let config = EncoderConfig::new()
                .bitrate(BitRate::from_bps(self.target.bitrate_kbps * 1000))
                .max_frame_rate(FrameRate::from_hz(self.target.frame_rate as f32))
                .rate_control_mode(RateControlMode::Bitrate)
                .usage_type(UsageType::ScreenContentRealTime)
                .skip_frames(false);
            let encoder = Encoder::with_api_config(OpenH264API::from_source(), config)
                .map_err(MediaError::codec)?;
            self.encoder = Some(encoder);
        }
        self.encoder
            .as_mut()
            .ok_or(MediaError::Codec("encoder missing".into()))
    }
}

impl VideoEncoder for OpenH264Encoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let (width, height) = (
            frame.size().width() as usize,
            frame.size().height() as usize,
        );
        // OpenH264 reads I420: separate U and V planes.
        let mut planes = std::mem::take(&mut self.planes);
        planes.clear();
        planes.extend(frame.chroma().iter().step_by(2));
        planes.extend(frame.chroma().iter().skip(1).step_by(2));
        let (u, v) = planes.split_at(planes.len() / 2);
        let yuv = YUVSlices::new(
            (frame.luma(), u, v),
            (width, height),
            (width, width / 2, width / 2),
        );
        let encoder = self.encoder()?;
        if wanted == FrameKind::Key {
            encoder.force_intra_frame();
        }
        let encoded = encoder.encode(&yuv).map_err(MediaError::codec)?;
        let kind = encoded.frame_type();
        let data = encoded.to_vec();
        self.planes = planes;
        if matches!(kind, FrameType::Skip | FrameType::Invalid) || data.is_empty() {
            return Ok(None);
        }
        let kind = if kind == FrameType::IDR {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        EncodedFrame::new(data, kind, frame.timestamp()).map(Some)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        // With no API to change the bitrate live (it would need `unsafe`),
        // the test encoder is recreated: only for a real change.
        let ratio = f64::from(target.bitrate_kbps) / f64::from(self.target.bitrate_kbps.max(1));
        if target.frame_rate != self.target.frame_rate || !(0.8..1.25).contains(&ratio) {
            self.target = target;
            self.encoder = None;
        }
        Ok(())
    }
}

/// Test H.264 decoder (OpenH264).
pub(crate) struct OpenH264Decoder {
    decoder: Decoder,
}

impl OpenH264Decoder {
    pub(crate) fn new() -> Result<Self, MediaError> {
        Ok(Self {
            decoder: Decoder::new().map_err(MediaError::codec)?,
        })
    }
}

impl VideoDecoder for OpenH264Decoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let Some(yuv) = self.decoder.decode(data).map_err(MediaError::codec)? else {
            return Ok(None);
        };
        let (width, height) = yuv.dimensions();
        let (y_stride, u_stride, v_stride) = yuv.strides();
        let size = FrameSize::new(width as u32, height as u32)?;
        let mut data = Vec::with_capacity(size.nv12_len());
        for row in yuv.y().chunks(y_stride).take(height) {
            data.extend_from_slice(&row[..width]);
        }
        let rows = yuv.u().chunks(u_stride).zip(yuv.v().chunks(v_stride));
        for (u, v) in rows.take(height / 2) {
            for (u, v) in u[..width / 2].iter().zip(&v[..width / 2]) {
                data.extend_from_slice(&[*u, *v]);
            }
        }
        VideoFrame::new(size, ColorRange::Limited, Duration::ZERO, data).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{pattern, psnr, read_pattern};
    use super::*;

    #[test]
    fn the_test_codec_round_trips_above_30_db() {
        let size = FrameSize::new(640, 360).unwrap();
        let mut encoder = OpenH264Encoder::default();
        let mut decoder = OpenH264Decoder::new().unwrap();
        let mut keyframes = 0;
        for index in 0..10 {
            let sent = pattern(size, 1, index);
            let encoded = encoder
                .encode(
                    &sent,
                    if index == 5 {
                        FrameKind::Key
                    } else {
                        FrameKind::Delta
                    },
                )
                .unwrap()
                .unwrap();
            keyframes += usize::from(encoded.is_keyframe());
            // Annex B: a start code at the head.
            assert!(encoded.data().starts_with(&[0, 0, 0, 1]));
            let decoded = decoder.decode(encoded.data()).unwrap().unwrap();
            assert_eq!(read_pattern(&decoded), (1, index));
            assert!(psnr(&sent, &decoded) > 30.0, "{}", psnr(&sent, &decoded));
        }
        // The first image and the requested one.
        assert_eq!(keyframes, 2);
    }
}
