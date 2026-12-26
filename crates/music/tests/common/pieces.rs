//! Pieces of music asked by the fake server, and how their sound comes.

use std::ops::Range;

use disvoice_music::sounds::SoundLimits;
use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, FromCompanion, MusicFrameIndex, StreamId, ToCompanion,
};
use disvoice_protocol::{PlaybackDuration, VideoId};

use super::extractor::Step;
use super::program::{Program, program_with, quick};
use super::server::{FakeServer, Said, Session};
use super::webm;

pub const VIDEO: &str = "-1B2c3D4e5F";
pub const OTHER: &str = "aaaaaaaaaaa";

fn video(id: &str) -> VideoId {
    VideoId::new(id).unwrap()
}

/// Download of a whole file, in one go.
pub fn whole(frames: u32) -> Vec<Step> {
    vec![Step::Start(60_000), Step::Bytes(webm::file(frames))]
}

/// Download that stops after its first half, as long as it is not released.
pub fn in_two(frames: u32) -> Vec<Step> {
    let file = webm::file(frames);
    let (first, second) = file.split_at(file.len() / 2);
    vec![
        Step::Start(60_000),
        Step::Bytes(first.to_vec()),
        Step::Wait,
        Step::Bytes(second.to_vec()),
    ]
}

pub fn opened(stream: u32) -> FromCompanion {
    FromCompanion::Opened {
        stream: StreamId(stream),
        duration_ms: PlaybackDuration::new(60_000).unwrap(),
    }
}

impl Session {
    pub async fn open(&mut self, stream: u32, id: &str) {
        let (stream, video_id) = (StreamId(stream), video(id));
        self.send(&ToCompanion::Open { stream, video_id }).await;
    }

    pub async fn opened(&mut self, stream: u32) {
        assert_eq!(self.receive().await, opened(stream));
    }

    /// The next two messages, in any order.
    pub async fn both(&mut self, one: FromCompanion, other: FromCompanion) {
        let first = self.receive().await;
        let missing = if first == one {
            other
        } else {
            assert_eq!(first, other);
            one
        };
        assert_eq!(self.receive().await, missing);
    }

    pub async fn ask(&mut self, stream: u32, from: u64, count: u64) {
        let read = ToCompanion::Read {
            stream: StreamId(stream),
            from: MusicFrameIndex::new(from).unwrap(),
            count: BlockLength::new(count).unwrap(),
        };
        self.send(&read).await;
    }

    pub async fn close(&mut self, stream: u32) {
        let stream = StreamId(stream);
        self.send(&ToCompanion::Close { stream }).await;
    }

    /// Next message: these frames, unchanged.
    pub async fn frames(&mut self, stream: u32, frames: Range<u32>) {
        match self.said().await {
            Some(Said::Block(block)) => {
                assert_eq!(block.stream(), StreamId(stream));
                assert_eq!(block.from().get(), u64::from(frames.start));
                let sent: Vec<_> = block.into_frames();
                let sent: Vec<_> = sent.iter().map(|f| f.as_bytes().to_vec()).collect();
                assert_eq!(sent, frames.map(webm::frame).collect::<Vec<_>>());
            }
            other => panic!("frames expected: {other:?}"),
        }
    }

    pub async fn end(&mut self, stream: u32, frames: u64) {
        let end = FromCompanion::End {
            stream: StreamId(stream),
            frames: MusicFrameIndex::new(frames).unwrap(),
        };
        assert_eq!(self.receive().await, end);
    }

    pub async fn failed(&mut self, stream: u32, reason: CompanionFailure) {
        let stream = StreamId(stream);
        let failed = FromCompanion::StreamFailed { stream, reason };
        assert_eq!(self.receive().await, failed);
    }
}

pub async fn connected() -> (FakeServer, Program, Session) {
    connected_with(SoundLimits::default()).await
}

pub async fn connected_with(limits: SoundLimits) -> (FakeServer, Program, Session) {
    let server = FakeServer::start().await;
    let program = program_with(&server, quick(), limits);
    let (session, _) = server.accepted().await;
    (server, program, session)
}
