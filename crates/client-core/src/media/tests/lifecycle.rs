//! Fin de vie de la chaîne : lâchée sans `close`, ou session perdue sous
//! un partage qui démarre. Sans serveur : rien n'a besoin d'être négocié.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_protocol::{ShareSource, UserId, VideoBitrate};
use tokio::sync::mpsc;

use super::super::fake::{OpenH264Decoder, OpenH264Encoder, pattern};
use super::super::traits::{CaptureRequest, Delivery, FrameSink, ShareAudioSink};
use super::{FrameSize, MediaError, PreparedShare, ScreenShare, ShareInputs, WAIT};
use crate::media::{ScreenSource, ShareAudioSource};

/// Source d'écran qui garde son entrée, pour voir quand la chaîne la ferme.
#[derive(Clone, Default)]
struct Probe {
    frames: Arc<Mutex<Option<FrameSink>>>,
    audio: Arc<Mutex<Option<ShareAudioSink>>>,
}

impl Probe {
    /// La chaîne a-t-elle lâché l'image et le son ?
    fn closed(&self) -> bool {
        let frame = pattern(FrameSize::new(64, 36).unwrap(), 1, 0);
        let frames = self.frames.lock().unwrap();
        let audio = self.audio.lock().unwrap();
        frames
            .as_ref()
            .is_some_and(|sink| sink.push(frame) == Delivery::Closed)
            && audio.as_ref().is_some_and(ShareAudioSink::is_closed)
    }

    async fn wait_closed(&self) {
        tokio::time::timeout(WAIT, async {
            while !self.closed() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("fils du partage arrêtés");
    }
}

impl ScreenSource for Probe {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, _request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        *self.frames.lock().unwrap() = Some(sink);
        Ok(())
    }
}

impl ShareAudioSource for Probe {
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError> {
        *self.audio.lock().unwrap() = Some(sink);
        Ok(())
    }
}

async fn open() -> ScreenShare {
    let me = UserId::new(1).unwrap();
    ScreenShare::open(IpAddr::V4(Ipv4Addr::LOCALHOST), me)
        .await
        .unwrap()
}

async fn prepared(probe: &Probe) -> PreparedShare {
    let inputs = ShareInputs {
        screen: Box::new(probe.clone()),
        audio: Some(Box::new(probe.clone())),
        encoder: Box::new(OpenH264Encoder::default()),
        quality: Default::default(),
    };
    PreparedShare::start(inputs).await.unwrap()
}

/// A3 : lâchée sans `close`, la chaîne arrête ses fils d'encodage et de
/// décodage et sa tâche (socket et `Rtc` lâchés).
#[tokio::test(flavor = "multi_thread")]
async fn a_chain_dropped_without_close_stops_everything() {
    let mut share = open().await;
    let probe = Probe::default();
    share
        .start_sharing(prepared(&probe).await, VideoBitrate::DEFAULT)
        .await
        .unwrap();
    let (audio, _received) = mpsc::channel(16);
    let decoder = Box::new(OpenH264Decoder::new().unwrap());
    share
        .watch(UserId::new(2).unwrap(), decoder, audio)
        .await
        .unwrap();
    let mut frames = share.frames().unwrap();
    let mut session = share.connection_state();
    assert!(!probe.closed());

    drop(share);
    probe.wait_closed().await;
    // Tâche finie : l'état de la session n'a plus d'émetteur ; fil de
    // décodage fini : la dernière image non plus.
    let ended = tokio::time::timeout(WAIT, async {
        (
            session.changed().await.is_err(),
            frames.changed().await.is_err(),
        )
    });
    assert_eq!(ended.await.unwrap(), (true, true));
}

/// R2 : un partage qui ne peut pas être relié à la session (perdue) n'est
/// pas noté en cours, et ses fils s'arrêtent.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_that_cannot_start_leaves_nothing_behind() {
    let mut share = open().await;
    share.lose_session().await;
    let probe = Probe::default();
    let started = share
        .start_sharing(prepared(&probe).await, VideoBitrate::DEFAULT)
        .await;
    assert!(started.is_err());
    assert!(!share.is_sharing());
    assert_eq!(share.send_state(), None);
    probe.wait_closed().await;
}

/// Une source qui s'arrête d'elle-même (fenêtre fermée, écran débranché) le
/// dit à la chaîne, qui le dit à l'appelant ; après l'arrêt du partage, plus
/// rien n'est suivi.
#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_ends_by_itself_is_reported() {
    let mut share = open().await;
    assert!(share.source_ended().is_none());
    let probe = Probe::default();
    share
        .start_sharing(prepared(&probe).await, VideoBitrate::DEFAULT)
        .await
        .unwrap();
    let mut ended = share.source_ended().expect("partage en cours");
    assert!(!*ended.borrow());
    let sink = probe
        .frames
        .lock()
        .unwrap()
        .clone()
        .expect("capture démarrée");
    sink.end();
    tokio::time::timeout(WAIT, ended.wait_for(|ended| *ended))
        .await
        .expect("fin de la source signalée")
        .unwrap();
    share.stop_sharing().await;
    assert!(share.source_ended().is_none());
    probe.wait_closed().await;
    share.close().await;
}
