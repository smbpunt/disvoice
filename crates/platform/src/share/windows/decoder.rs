//! Décodeur H.264 de Media Foundation ([`VideoDecoder`]) : Annex B → NV12
//! en mémoire, recadré à la taille du SPS (le décodeur rend des tampons
//! alignés, 1088 lignes pour du 1080p).
//!
//! Le MFT (« H264 Video Decoder MFT » de Microsoft, synchrone, faible
//! latence, sans carte graphique) vit dans son propre fil COM ([`Worker`]).
//! Il est créé au premier SPS reçu, et recréé si la taille change. Avant
//! la première image clé, chaque image est refusée par une erreur : la
//! chaîne redemande alors une image clé.

mod output;

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError, VideoDecoder, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MSH264DecoderMFT, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFTransform, MF_E_NOTACCEPTING,
    MF_LOW_LATENCY, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFVideoFormat_H264,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::core::Interface as _;

use self::output::OutputLayout;
use super::com::{Worker, failed};
use super::h264::{first_sps, picture_size};
use super::mf::{
    MAX_OUTPUTS_PER_DRAIN, Output, memory_sample, process_output, set_codec_value, video_type,
};
use super::mfplat::Mfplat;
use super::ticks::frame_ticks;

/// Attente maximale d'une réponse du décodeur.
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Attente maximale quand l'image porte un SPS : le décodeur peut être
/// (re)créé pendant l'appel.
const OPEN_WAIT: Duration = Duration::from_secs(10);

/// Cadence annoncée au décodeur (sans effet sur le décodage).
const NOMINAL_RATE: u32 = 30;

type Reply = Result<Option<VideoFrame>, MediaError>;

/// Décodeur H.264 de Media Foundation.
pub(super) struct MfDecoder {
    worker: Worker<Vec<u8>, Reply>,
}

impl MfDecoder {
    /// Démarre le fil du décodeur (COM et Media Foundation) ; le MFT est
    /// créé au premier SPS.
    pub(super) fn new() -> Result<Self, MediaError> {
        let worker = Worker::spawn(
            "décodeur H.264",
            |api| Ok(DecoderState { api, session: None }),
            |state: &mut DecoderState, data: Vec<u8>| state.decode(&data),
        )?;
        Ok(Self { worker })
    }
}

impl VideoDecoder for MfDecoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let wait = if first_sps(data).is_some() {
            OPEN_WAIT
        } else {
            CALL_WAIT
        };
        self.worker.call(data.to_vec(), wait)?
    }
}

struct DecoderState {
    api: Mfplat,
    session: Option<DecodeSession>,
}

impl DecoderState {
    fn decode(&mut self, data: &[u8]) -> Reply {
        if let Some(sps) = first_sps(data) {
            let (width, height) =
                picture_size(sps).ok_or_else(|| MediaError::Codec("SPS illisible".into()))?;
            let size = FrameSize::new(width, height)?;
            if self
                .session
                .as_ref()
                .is_none_or(|session| session.size != size)
            {
                self.session = None;
                self.session = Some(DecodeSession::open(self.api, size)?);
            }
        }
        let Some(session) = self.session.as_mut() else {
            return Err(MediaError::Codec("en attente d'une image clé".into()));
        };
        let decoded = session.decode(data);
        if decoded.is_err() {
            // MFT en erreur : recréé à la prochaine image clé (la chaîne en
            // redemande une sur cette erreur).
            self.session = None;
        }
        decoded
    }
}

/// MFT décodeur ouvert pour une taille.
struct DecodeSession {
    api: Mfplat,
    transform: IMFTransform,
    size: FrameSize,
    layout: OutputLayout,
    /// Numéro de l'image suivante (horodatage interne au MFT).
    index: i64,
}

impl DecodeSession {
    fn open(api: Mfplat, size: FrameSize) -> Result<Self, MediaError> {
        // SAFETY: MFT créé, réglé et utilisé dans ce fil (appartement
        // multithread du `Worker`) ; types de média complets.
        let transform = unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).map_err(
                    |error| MediaError::Unavailable(format!("décodeur H.264 : {error}")),
                )?;
            if let Ok(attributes) = transform.GetAttributes() {
                let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            if let Ok(codec) = transform.cast::<ICodecAPI>() {
                set_codec_value(&codec, &CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            }
            let input = video_type(api, &MFVideoFormat_H264, size, NOMINAL_RATE)?;
            transform
                .SetInputType(0, &input, 0)
                .map_err(failed("SetInputType (H.264)"))?;
            transform
        };
        let layout = OutputLayout::negotiate(&transform, size)?;
        // SAFETY: MFT réglé, début du flux.
        unsafe {
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .and_then(|()| transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0))
                .map_err(failed("début du flux"))?;
        }
        Ok(Self {
            api,
            transform,
            size,
            layout,
            index: 0,
        })
    }

    /// Donne une image ; rend la dernière image décodée prête.
    fn decode(&mut self, data: &[u8]) -> Reply {
        let duration = frame_ticks(NOMINAL_RATE);
        let sample = memory_sample(self.api, data, self.index * duration, duration)?;
        self.index += 1;
        let mut latest = None;
        // SAFETY: échantillon complet, MFT en cours de flux, dans son fil.
        match unsafe { self.transform.ProcessInput(0, &sample, 0) } {
            Err(error) if error.code() == MF_E_NOTACCEPTING => {
                // Des sorties attendent : on les lit, puis on redonne
                // l'image une fois.
                self.drain(&mut latest)?;
                // SAFETY: idem.
                unsafe { self.transform.ProcessInput(0, &sample, 0) }
                    .map_err(failed("ProcessInput"))?;
            }
            other => other.map_err(failed("ProcessInput"))?,
        }
        self.drain(&mut latest)?;
        Ok(latest)
    }

    /// Lit les sorties prêtes ([`MAX_OUTPUTS_PER_DRAIN`] au plus) ; garde
    /// la plus récente.
    fn drain(&mut self, latest: &mut Option<VideoFrame>) -> Result<(), MediaError> {
        for _ in 0..MAX_OUTPUTS_PER_DRAIN {
            match process_output(self.api, &self.transform)? {
                Output::NeedMoreInput => return Ok(()),
                Output::StreamChange => {
                    self.layout = OutputLayout::negotiate(&self.transform, self.size)?;
                }
                Output::Sample(sample) => *latest = Some(self.layout.read(&sample, self.size)?),
            }
        }
        Err(MediaError::Codec(
            "le décodeur ne cesse de rendre des sorties".into(),
        ))
    }
}
