//! What the tests of the webcam are played on: the complete engine of Alice
//! with fake cameras, codecs that write down every image they encode, and Bob,
//! admin, connected directly to the real server.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ChannelName, ChannelType, ClientMessage, SelfVoice, ServerMessage, UserId,
    VideoDefinition, VideoEvent, VideoKind, VideoLimits, VideoRequest, ViewAudio, ViewVersion,
    WebcamDefinition,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use super::super::profile::reader;
use super::super::share_faults::until;
use super::super::voice::join_salon;
use super::super::{Client, WAIT, channel, server_on};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, WebcamIntent};
use crate::app::runtime::{ShareBackend, WatchedVideos};
use crate::app::view::{CameraPreviewView, WebcamSendingView};
use crate::connection::Connection;
use crate::media::fake::camera::{FakeCameras, Light};
use crate::media::fake::{OpenH264Decoder, OpenH264Encoder, read_pattern};
use crate::media::fake_backend::FakeShareSystem;
use crate::media::views::{ViewList, WantedVideo};
use crate::media::{
    EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, SourcePicker, VideoCodecs,
    VideoDecoder, VideoEncoder, VideoFrame, VideoId,
};

/// Observation of an absence.
pub(super) const QUIET: Duration = Duration::from_millis(500);

/// Label of the screen that Alice shares.
pub(super) const SCREEN: u8 = 9;

/// An image given to an encoder: its label, its number and its size.
pub(super) type Shot = (u8, u32, FrameSize);

/// OpenH264 codecs that write down every image they are given.
#[derive(Clone, Default)]
pub(super) struct Recorder(Arc<Mutex<Vec<Shot>>>);

impl Recorder {
    pub(super) fn shots(&self) -> Vec<Shot> {
        self.0.lock().unwrap().clone()
    }

    /// Waits for three new images with this label.
    pub(super) async fn films(&self, tag: u8) {
        let from = self.shots().len();
        until("new images encoded", || {
            let shots = self.shots();
            shots[from..].iter().filter(|shot| shot.0 == tag).count() >= 3
        })
        .await;
    }
}

impl VideoCodecs for Recorder {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Ok(Box::new(RecordingEncoder {
            inner: OpenH264Encoder::default(),
            recorder: self.clone(),
        }))
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Ok(Box::new(OpenH264Decoder::new()?))
    }
}

struct RecordingEncoder {
    inner: OpenH264Encoder,
    recorder: Recorder,
}

impl VideoEncoder for RecordingEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let (tag, index) = read_pattern(frame);
        let shot = (tag, index, frame.size());
        self.recorder.0.lock().unwrap().push(shot);
        self.inner.encode(frame, wanted)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.inner.set_target(target)
    }
}

/// Does this message start or stop a webcam?
pub(super) fn about_webcam(message: &ClientMessage) -> bool {
    matches!(
        message,
        ClientMessage::Video(VideoRequest::StartWebcam | VideoRequest::StopWebcam { .. })
    )
}

pub(super) struct Stage {
    /// `None` while it is stopped.
    pub(super) server: Option<RunningServer>,
    pub(super) alice: Client,
    pub(super) alice_id: UserId,
    pub(super) cameras: FakeCameras,
    pub(super) codecs: Recorder,
    /// Admin, in "salon" too.
    pub(super) bob: Connection,
    pub(super) salon: ChannelId,
    views: ViewList,
    pub(super) data: TempDir,
    _bob_dir: TempDir,
}

impl Stage {
    /// The system has its own picker, which answers with the screen [`SCREEN`].
    pub(super) async fn set() -> Self {
        Self::with_picker(Arc::new(FakeShareSystem::new(SCREEN))).await
    }

    pub(super) async fn with_picker(picker: Arc<dyn SourcePicker>) -> Self {
        let data = tempfile::tempdir().expect("temporary folder");
        let server = server_on(data.path(), 0).await;
        let (cameras, codecs) = (FakeCameras::default(), Recorder::default());
        let backend = ShareBackend {
            picker,
            codecs: Arc::new(codecs.clone()),
            cameras: Some(Arc::new(cameras.clone())),
        };
        let mut alice = Client::launch_sharing(backend).await;
        alice.add_server(&server, "alice").await;
        join_salon(&mut alice).await;
        let salon = channel(&alice.views.borrow(), "salon").expect("salon").id;
        let (bob, bob_dir) = reader(&server).await;
        let mut users = bob.welcome().server.users.iter();
        let alice_id = users
            .find(|user| user.nickname.as_str() == "alice")
            .expect("Alice online")
            .user_id;
        let token = server.admin_token().expect("first-start token");
        let mut stage = Self {
            server: Some(server),
            alice,
            alice_id,
            cameras,
            codecs,
            bob,
            salon,
            views: ViewList::default(),
            data,
            _bob_dir: bob_dir,
        };
        stage
            .bob_asks(ClientMessage::RedeemAdminToken { token })
            .await;
        stage
            .bob_asks(ClientMessage::JoinVoice {
                channel_id: salon,
                self_voice: SelfVoice::Open,
            })
            .await;
        stage
    }

    /// Next message that Bob receives and `wanted` keeps.
    pub(super) async fn bob_sees<T>(&mut self, wanted: impl Fn(&ServerMessage) -> Option<T>) -> T {
        let reading = async {
            loop {
                let message = self.bob.next_message().await.expect("message");
                if let Some(found) = wanted(&message) {
                    return found;
                }
            }
        };
        let read = tokio::time::timeout(WAIT, reading).await;
        read.expect("message never received by Bob")
    }

    /// Request of Bob, accepted by the server.
    pub(super) async fn bob_asks(&mut self, message: ClientMessage) {
        let label = format!("{message:?}");
        let id = self.bob.send(message).await.expect("sent by Bob");
        self.bob_sees(|reply| match reply {
            ServerMessage::Ack { request_id } if *request_id == id => Some(()),
            ServerMessage::Error { request_id, .. } if *request_id == Some(id) => {
                panic!("{label}: {reply:?}")
            }
            _ => None,
        })
        .await;
    }

    /// Bob asks for these videos of Alice, and no other, in full: Alice is told
    /// to encode them.
    pub(super) async fn bob_watches(&mut self, kinds: &[VideoKind]) {
        let user = self.alice_id;
        let wanted = |kind: &VideoKind| WantedVideo {
            video: VideoId { user, kind: *kind },
            version: ViewVersion::Full,
            audio: ViewAudio::On,
        };
        self.views
            .show(&kinds.iter().map(wanted).collect::<Vec<_>>());
        // The same list counts again: that of a webcam turned off is over.
        self.views.send_again();
        let (number, message) = self.views.next().expect("list to send");
        self.bob_asks(message).await;
        assert!(self.views.accepted(number));
    }

    /// Bob watches the share of Alice once it is announced.
    pub(super) async fn bob_watches_share(&mut self) {
        let alice = self.alice_id;
        self.bob_sees(|message| match message {
            ServerMessage::ShareStarted { share } => (share.user_id == alice).then_some(()),
            _ => None,
        })
        .await;
        self.bob_watches(&[VideoKind::Share]).await;
    }

    /// The server announces that the webcam of Alice is off.
    pub(super) async fn announced_off(&mut self) {
        let alice = self.alice_id;
        self.bob_sees(|message| match message {
            ServerMessage::Video(VideoEvent::WebcamStopped { user_id, .. }) => {
                (*user_id == alice).then_some(())
            }
            _ => None,
        })
        .await;
    }

    /// Another voice channel, created by Bob.
    pub(super) async fn other_channel(&mut self) -> ChannelId {
        let name = ChannelName::new("autre").expect("name");
        let created = ClientMessage::CreateChannel {
            category_id: None,
            name: name.clone(),
            channel_type: ChannelType::Voice,
        };
        self.bob.send(created).await.expect("sent by Bob");
        self.bob_sees(|message| match message {
            ServerMessage::LayoutChanged { channels, .. } => {
                let mut channels = channels.iter();
                channels
                    .find(|channel| channel.name == name)
                    .map(|channel| channel.id)
            }
            _ => None,
        })
        .await
    }

    pub(super) fn act(&self, action: WebcamIntent) {
        self.alice.send(Intent::Webcam(action));
    }

    pub(super) fn launcher(&self, action: LauncherIntent) {
        self.alice.send(Intent::Launcher(action));
    }

    /// To the settings, then "Share".
    pub(super) fn share(&self) {
        self.launcher(LauncherIntent::Next);
        self.launcher(LauncherIntent::Share);
    }

    /// The camera `tag` chosen in the launcher, opened on its tab first.
    pub(super) fn choose(&self, tag: u8, definition: VideoDefinition) {
        self.launcher(LauncherIntent::Open(LauncherTab::Cameras));
        self.launcher(LauncherIntent::ShowTab(LauncherTab::Cameras));
        self.act(WebcamIntent::Choose {
            camera: FakeCameras::key(tag),
            definition: WebcamDefinition::new(definition).unwrap(),
        });
    }

    /// The camera `tag`, seen in the launcher.
    pub(super) async fn preview(&mut self, tag: u8) {
        self.choose(tag, VideoDefinition::P480);
        let cameras = self.cameras.clone();
        self.alice
            .wait("the camera in the launcher", |view| {
                view.webcam.preview == CameraPreviewView::Open && cameras.is_on(tag)
            })
            .await;
        let mut images = self.alice.app.cameras();
        let shown = tokio::time::timeout(WAIT, async {
            loop {
                let preview = images.borrow_and_update().preview.clone();
                let frame = preview.and_then(|preview| preview.borrow().clone());
                if frame.is_some_and(|frame| read_pattern(&frame).0 == tag) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        shown.await.expect("image of the preview");
    }

    /// The preview of the launcher shows this source; returns its image, as it
    /// is drawn.
    pub(super) async fn shows(&self, tag: u8, read: impl Fn(&VideoFrame) -> u8) -> VideoFrame {
        drawn(self.alice.app.launcher_preview(), tag, read).await
    }

    /// Same for the call view, where my own share is drawn (F459).
    pub(super) async fn shows_mine(&self, tag: u8) {
        let read = |frame: &VideoFrame| read_pattern(frame).0;
        drawn(self.alice.app.own_videos(), tag, read).await;
    }

    /// The webcam of Alice reaches this state.
    pub(super) async fn sending(&mut self, state: WebcamSendingView) {
        self.alice
            .wait("the state of the webcam", |view| {
                view.webcam.sending == state
            })
            .await;
    }

    /// The camera `tag` films for the channel, and Bob watches it.
    pub(super) async fn film(&mut self, tag: u8) {
        self.preview(tag).await;
        self.share();
        self.sending(WebcamSendingView::On).await;
        self.bob_watches(&[VideoKind::Webcam]).await;
        self.codecs.films(tag).await;
    }

    /// The camera `tag` is released, and the application says it is not used.
    pub(super) async fn off(&mut self, tag: u8) {
        until("the camera released", || !self.cameras.is_on(tag)).await;
        self.alice
            .wait("no camera in use", |view| {
                let webcam = view.webcam;
                webcam.preview == CameraPreviewView::Off && webcam.sending == WebcamSendingView::Off
            })
            .await;
        let images = self.alice.app.cameras().borrow().clone();
        assert!(images.preview.is_none() && images.sent.is_none());
    }

    /// Cameras opened so far.
    pub(super) fn openings(&self) -> usize {
        let on = |light: &Light| matches!(light, Light::On(_));
        self.cameras
            .lights()
            .iter()
            .filter(|light| on(light))
            .count()
    }

    pub(super) async fn set_limits(&mut self, limits: VideoLimits) {
        let limits = VideoRequest::SetVideoLimits {
            limits: limits.into(),
        };
        self.bob_asks(ClientMessage::Video(limits)).await;
    }

    /// Port of the server.
    pub(super) fn port(&self) -> u16 {
        let server = self.server.as_ref().expect("server running");
        server.local_addr().port()
    }

    /// Stops the server; returns its port.
    pub(super) async fn stop_server(&mut self) -> u16 {
        let port = self.port();
        self.server.take().expect("server running").shutdown().await;
        port
    }

    pub(super) async fn end(mut self) {
        self.stop_server().await;
        self.alice.shutdown().await;
    }
}

/// Waits for this source among the images prepared for the screen.
async fn drawn(shown: WatchedVideos, tag: u8, read: impl Fn(&VideoFrame) -> u8) -> VideoFrame {
    let looking = async {
        loop {
            let picture = shown.borrow().first().map(|video| video.pictures.clone());
            let picture = picture.and_then(|picture| picture.borrow().clone());
            if let Some(picture) = picture.filter(|picture| read(picture.frame()) == tag) {
                return VideoFrame::clone(picture.frame());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let looking = tokio::time::timeout(WAIT, looking).await;
    looking.expect("image prepared for the screen")
}
