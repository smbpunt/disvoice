//! Opus packets of a WebM file, by `symphonia-format-mkv` and by
//! `webm-iterable`, to compare them.

use std::io::{Read, Seek};

use anyhow::{Context, Result, bail};
use symphonia_core::codecs::CodecParameters;
use symphonia_core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia_core::formats::{FormatReader, SeekMode, SeekTo};
use symphonia_core::io::MediaSourceStream;
use symphonia_core::units::Timestamp;
use symphonia_format_mkv::MkvReader;
use webm_iterable::WebmIterator;
use webm_iterable::matroska_spec::{Block, Master, MatroskaSpec, SimpleBlock};

use crate::growing::{Budget, Shared, Source};

/// Header, index and tags together: 1.2 MB would be an index of 10 hours.
const OPEN_BUDGET: u64 = 2 * 1024 * 1024;
/// One packet, plus the 32 KB the reader takes in advance.
const PACKET_BUDGET: u64 = 128 * 1024;
/// A seek reads the packets from the start of the cluster (10 s).
const SEEK_BUDGET: u64 = 2 * 1024 * 1024;

pub struct Demuxer {
    reader: MkvReader<'static>,
    budget: Budget,
    track: u32,
    pub channels: usize,
    pub duration: Option<u64>,
}

pub struct Frame {
    pub pts: i64,
    pub data: Box<[u8]>,
}

impl Demuxer {
    pub fn open<R>(inner: R, shared: Option<Shared>) -> Result<Self>
    where
        R: Read + Seek + Send + Sync + 'static,
    {
        let budget = Budget::default();
        budget.set(OPEN_BUDGET);
        let source = Source::new(inner, shared, budget.clone());
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let reader = MkvReader::try_new(stream, Default::default())?;
        let [track] = reader.tracks() else {
            bail!("{} tracks", reader.tracks().len());
        };
        let Some(CodecParameters::Audio(audio)) = &track.codec_params else {
            bail!("no audio");
        };
        if audio.codec != CODEC_ID_OPUS || audio.sample_rate != Some(48_000) {
            bail!("not Opus at 48 kHz");
        }
        Ok(Self {
            track: track.id,
            channels: audio.channels.as_ref().map_or(0, |c| c.count()),
            duration: reader.media_info().duration.map(|d| d.get()),
            budget,
            reader,
        })
    }

    pub fn next(&mut self) -> Result<Option<Frame>> {
        self.budget.set(PACKET_BUDGET);
        Ok(self.reader.next_packet()?.map(|p| Frame {
            pts: p.pts.get(),
            data: p.data,
        }))
    }

    pub fn seek(&mut self, millis: i64) -> Result<i64> {
        self.budget.set(SEEK_BUDGET);
        let to = SeekTo::Timestamp {
            ts: Timestamp::new(millis),
            track_id: self.track,
        };
        Ok(self.reader.seek(SeekMode::Accurate, to)?.actual_ts.get())
    }
}

/// The same packets with the fallback library. Its limit on the size of an
/// element (4 GB) also applies to the segment, so it cannot be a small one.
pub fn with_webm_iterable<R: Read>(mut from: R, mut each: impl FnMut(i64, &[u8])) -> Result<()> {
    let mut iterator = WebmIterator::with_capacity(&mut from, &[], 64 * 1024);
    let mut cluster = 0i64;
    for tag in &mut iterator {
        match tag.context("webm-iterable")? {
            MatroskaSpec::Timestamp(at) => cluster = at as i64,
            MatroskaSpec::SimpleBlock(bytes) => {
                let block: SimpleBlock = bytes.as_slice().try_into()?;
                for frame in block.read_frame_data()? {
                    each(
                        cluster.saturating_add(i64::from(block.timestamp)),
                        frame.data,
                    );
                }
            }
            // The last packet, with its padding, comes in a group.
            MatroskaSpec::Block(bytes) => {
                let block: Block = bytes.as_slice().try_into()?;
                for frame in block.read_frame_data()? {
                    each(
                        cluster.saturating_add(i64::from(block.timestamp)),
                        frame.data,
                    );
                }
            }
            MatroskaSpec::Segment(Master::End) => break,
            _ => {}
        }
    }
    Ok(())
}
