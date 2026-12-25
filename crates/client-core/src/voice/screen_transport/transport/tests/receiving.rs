//! Three shares and four webcams received on an established session (F461),
//! with a str0m `Rtc` in the role of the server, which writes the marks.

use std::sync::mpsc::{Receiver, sync_channel};

use disvoice_protocol::{
    MAX_SHARES_PER_CHANNEL, UserId, VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI, VideoView,
    VideoViews, ViewAudio, ViewMark, ViewVersion,
};
use str0m::media::{MediaTime, Mid};
use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};

use super::link::{Server, WAIT, establish, exchange};
use super::*;
use crate::voice::IncomingFrame;
use crate::voice::screen_transport::{ReceivedVideo, ViewerRoutes};

/// Slots of the scene: three shares, then four webcams.
const SLOTS: [u64; 7] = [0, 1, 2, 3, 4, 5, 6];

/// Writes the mark given to the writer of a track, like the server.
#[derive(Debug)]
struct MarkWriter;

impl ExtensionSerializer for MarkWriter {
    fn write_to(&self, buffer: &mut [u8], values: &ExtensionValues) -> usize {
        let Some(ViewMark(mark)) = values.user_values.get::<ViewMark>() else {
            return 0;
        };
        buffer[0] = *mark;
        1
    }

    fn parse_value(&self, _: &[u8], _: &mut ExtensionValues) -> bool {
        false
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        true
    }
}

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

/// View of this slot: its mark and its user follow from it.
fn view(index: u64) -> VideoView {
    let slot = slot(index);
    VideoView {
        slot,
        mark: mark(index),
        user_id: user(index),
        kind: slot.kind(),
        version: ViewVersion::Full,
        audio: match slot.kind() {
            VideoKind::Share => ViewAudio::On,
            VideoKind::Webcam => ViewAudio::Off,
        },
    }
}

fn mark(index: u64) -> ViewMark {
    ViewMark(u8::try_from(index).unwrap() + 10)
}

fn user(index: u64) -> UserId {
    UserId::new(index + 100).unwrap()
}

/// What the decoder and the audio engine receive of a view.
struct Ends {
    video: Receiver<ReceivedVideo>,
    audio: mpsc::Receiver<IncomingFrame>,
}

struct Scene {
    client: Transport,
    server: Server,
    ends: Vec<Ends>,
    /// Pictures and sounds written so far, for their time.
    written: u64,
}

impl Scene {
    /// The seven views on an established session.
    async fn new() -> Self {
        let mut client = client().await;
        let rtc = server_with(|config| {
            let extension = Extension::with_serializer(VIEW_MARK_EXTENSION_URI, MarkWriter);
            config.set_extension(VIEW_MARK_EXTENSION_ID, extension)
        });
        let mut server = Server::on(rtc).await;
        let groups = SLOTS.map(|index| TrackGroup::Received(slot(index)));
        let offer = client.want(&groups).unwrap().unwrap();
        assert_eq!(offer.tracks.len(), 10, "seven pictures and three sounds");
        let answer = answer(&mut server.rtc, &offer);
        client.accept_answer(&answer).unwrap();
        let views = VideoViews::new(SLOTS.map(view).to_vec()).unwrap();
        client.execute(Order::Receive(views));
        let ends = SLOTS.map(|index| {
            let (video, received) = sync_channel(8);
            let (audio, heard) = mpsc::channel(8);
            let key = (slot(index), mark(index));
            client.execute(Order::Decoder(key, ViewerRoutes { video, audio }));
            Ends {
                video: received,
                audio: heard,
            }
        });
        establish(&mut client, &mut server).await;
        Self {
            client,
            server,
            ends: ends.into(),
            written: 0,
        }
    }

    fn mid(&self, role: TrackRole) -> Mid {
        self.client.negotiation.lines().mid(role).unwrap()
    }

    /// The server sends on this track, under this mark if there is one.
    fn write(&mut self, role: TrackRole, mark: Option<ViewMark>, data: &[u8]) {
        let mid = self.mid(role);
        let clock = match role {
            TrackRole::ViewAudio { .. } => str0m::media::Frequency::FORTY_EIGHT_KHZ,
            _ => str0m::media::Frequency::NINETY_KHZ,
        };
        self.written += 1;
        let time = MediaTime::new(self.written * 9_000, clock);
        let writer = self.server.rtc.writer(mid).unwrap();
        let pt = writer.payload_params().next().unwrap().pt();
        let writer = match mark {
            Some(mark) => writer.user_extension_value(mark),
            None => writer,
        };
        writer.write(pt, Instant::now(), time, data).unwrap();
        self.server.turn();
    }

    /// Key frame of this slot which carries `value`, and its sound if it is a
    /// share.
    fn relay(&mut self, index: u64, mark: Option<ViewMark>, value: u8) {
        let slot = slot(index);
        self.write(TrackRole::View { slot }, mark, &picture_of(value));
        if slot.kind() == VideoKind::Share {
            self.write(TrackRole::ViewAudio { slot }, mark, &[value; 20]);
        }
    }

    /// Next picture of this slot, then next sound if it is a share: values
    /// they carry, and who the sound is said to come from.
    async fn next(&mut self, index: usize) -> (u8, Option<(UserId, u8)>) {
        let arrived = async {
            let picture = loop {
                match self.ends[index].video.try_recv() {
                    Ok(picture) => break *picture.data.last().unwrap(),
                    Err(_) => exchange(&mut self.client, &mut self.server).await,
                }
            };
            if index >= MAX_SHARES_PER_CHANNEL {
                return (picture, None);
            }
            loop {
                match self.ends[index].audio.try_recv() {
                    Ok(sound) => break (picture, Some((sound.user_id, sound.payload[0]))),
                    Err(_) => exchange(&mut self.client, &mut self.server).await,
                }
            }
        };
        tokio::time::timeout(WAIT, arrived).await.expect("received")
    }
}

/// Key frame whose last byte is `value`.
fn picture_of(value: u8) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 1, 0x65];
    data.extend([0x55; 40]);
    data.push(value);
    data
}

/// F461: each picture and each sound reaches the decoder of its slot, the
/// sound under the name of its sharer. What comes under another mark, or
/// under none, was sent for another video: thrown away.
#[tokio::test]
async fn seven_videos_arrive_each_in_its_slot_and_the_wrong_marks_are_dropped() {
    let mut scene = Scene::new().await;
    for index in SLOTS {
        // The mark of the neighbour, then none.
        scene.relay(index, Some(mark((index + 1) % 7)), 200);
        scene.relay(index, None, 201);
        scene.relay(index, Some(mark(index)), 1 + index as u8);
    }
    for index in SLOTS {
        let value = 1 + index as u8;
        let (picture, sound) = scene.next(index as usize).await;
        assert_eq!(picture, value, "slot {index}");
        let heard = (index < 3).then_some((user(index), value));
        assert_eq!(sound, heard, "slot {index}");
    }
    let mut ends = scene.ends.iter_mut();
    let quiet = ends.all(|ends| ends.video.try_recv().is_err() && ends.audio.try_recv().is_err());
    assert!(quiet, "something else came through");
}

/// Datagrams already there are read in a row, up to a bound: the orders and
/// the outputs of the session do not wait for the end of a flood.
#[tokio::test]
async fn waiting_datagrams_are_read_by_batches() {
    let mut client = client().await;
    let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    for _ in 0..READ_BATCH + 10 {
        sender.send_to(&[0; 4], client.local).await.unwrap();
    }
    client.socket.readable().await.unwrap();
    let mut buffer = [0; DATAGRAM_BUFFER];
    client.read_waiting(&mut buffer);
    let left = std::iter::from_fn(|| client.socket.try_recv_from(&mut buffer).ok()).count();
    assert_eq!(left, 10);
}
