//! Un MFT encodeur en cours de flux : images données, sorties lues et
//! remises en forme (Annex B, SPS et PPS devant chaque IDR).
//!
//! MFT synchrone (logiciel) : `ProcessInput` puis `ProcessOutput` jusqu'à
//! « plus d'entrée ». MFT asynchrone (matériel) : il réclame ses entrées
//! (`METransformNeedInput`) et annonce ses sorties (`METransformHaveOutput`)
//! par des événements, lus ici sans attente ; une image arrivée sans
//! demande est perdue (l'encodeur est en retard), et la sortie d'une image
//! est attendue au plus la durée d'une image.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use disvoice_client_core::media::{EncodedFrame, EncoderTarget, FrameSize, MediaError, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncVideoForceKeyFrame, IMFMediaEventGenerator, IMFSample, IMFShutdown,
    METransformHaveOutput, METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE, MF_E_NOTACCEPTING,
    MF_EVENT_FLAG_NO_WAIT, MF_MT_MPEG_SEQUENCE_HEADER,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::Interface as _;

use super::super::com::failed;
use super::super::h264::{self, ParameterSets, StreamError};
use super::super::mf::{
    Output, blob, frame_ticks, from_ticks, memory_sample, process_output, sample_bytes,
    set_codec_value, to_ticks,
};
use super::EncoderChoice;
use super::mft::{self, Mft};

/// Pause entre deux lectures des événements d'un MFT asynchrone.
const EVENT_POLL: Duration = Duration::from_millis(1);

/// Secondes sans aucune sortie d'un MFT asynchrone avant de le déclarer
/// en échec (encodeur matériel qui refuse en silence les images en
/// mémoire) : la chaîne passe alors au logiciel.
const SILENT_SECONDS: u32 = 2;

/// Événements d'un MFT asynchrone, comptés depuis le dernier appel.
#[derive(Default)]
struct Events {
    need_input: u32,
    have_output: u32,
}

/// MFT encodeur ouvert pour une taille et une cadence.
pub(super) struct Session {
    mft: Mft,
    events: Option<IMFMediaEventGenerator>,
    size: FrameSize,
    frame_rate: u32,
    need_input: u32,
    /// Images données à un MFT asynchrone sans qu'aucune sortie ne
    /// vienne : au-delà de [`SILENT_SECONDS`], il est déclaré en échec.
    silent_frames: u32,
}

impl Session {
    pub(super) fn open(
        choice: EncoderChoice,
        size: FrameSize,
        target: EncoderTarget,
    ) -> Result<Self, MediaError> {
        let mft = mft::open(choice, size, target)?;
        let events = if mft.asynchronous {
            Some(
                mft.transform
                    .cast::<IMFMediaEventGenerator>()
                    .map_err(failed("IMFMediaEventGenerator"))?,
            )
        } else {
            None
        };
        Ok(Self {
            mft,
            events,
            size,
            frame_rate: target.frame_rate,
            need_input: 0,
            silent_frames: 0,
        })
    }

    pub(super) fn size(&self) -> FrameSize {
        self.size
    }

    pub(super) fn name(&self) -> &str {
        &self.mft.name
    }

    pub(super) fn is_hardware(&self) -> bool {
        self.mft.hardware
    }

    /// Nouveau débit, et nouvelle cadence à chaud : le type négocié garde
    /// la cadence d'ouverture (rouvrir le MFT forcerait une image clé à
    /// chaque baisse de cadence), seules les durées des images suivent.
    pub(super) fn retarget(&mut self, target: EncoderTarget) {
        self.frame_rate = target.frame_rate.max(1);
        if let Some(codec) = &self.mft.codec
            && !mft::apply_bitrate(codec, target.bitrate_kbps)
        {
            tracing::debug!("nouveau débit refusé par l'encodeur");
        }
    }

    /// Donne une image ; les images encodées prêtes vont dans `pending`.
    pub(super) fn encode(
        &mut self,
        frame: &VideoFrame,
        key: bool,
        params: &mut ParameterSets,
        pending: &mut VecDeque<EncodedFrame>,
    ) -> Result<(), MediaError> {
        let duration = frame_ticks(self.frame_rate);
        let sample = memory_sample(frame.data(), to_ticks(frame.timestamp()), duration)?;
        if key && let Some(codec) = &self.mft.codec {
            set_codec_value(
                codec,
                &CODECAPI_AVEncVideoForceKeyFrame,
                VARIANT::from(1u32),
            );
        }
        if self.events.is_some() {
            return self.encode_async(&sample, params, pending);
        }
        // SAFETY: échantillon complet, MFT synchrone en cours de flux, dans
        // le fil qui le possède.
        match unsafe { self.mft.transform.ProcessInput(0, &sample, 0) } {
            Err(error) if error.code() == MF_E_NOTACCEPTING => {
                // Des sorties attendent d'être lues : on les lit, puis on
                // redonne l'image une fois.
                self.drain(params, pending)?;
                // SAFETY: idem.
                unsafe { self.mft.transform.ProcessInput(0, &sample, 0) }
                    .map_err(failed("ProcessInput"))?;
            }
            other => other.map_err(failed("ProcessInput"))?,
        }
        self.drain(params, pending)
    }

    fn encode_async(
        &mut self,
        sample: &IMFSample,
        params: &mut ParameterSets,
        pending: &mut VecDeque<EncodedFrame>,
    ) -> Result<(), MediaError> {
        let before = pending.len();
        self.poll(params, pending)?;
        if self.need_input == 0 {
            tracing::trace!("encodeur matériel en retard : image perdue");
        } else {
            self.need_input -= 1;
            // SAFETY: le MFT a réclamé une entrée ; échantillon complet.
            unsafe { self.mft.transform.ProcessInput(0, sample, 0) }
                .map_err(failed("ProcessInput"))?;
            let deadline = Instant::now() + from_ticks(frame_ticks(self.frame_rate));
            while pending.len() == before && Instant::now() < deadline {
                std::thread::sleep(EVENT_POLL);
                self.poll(params, pending)?;
            }
        }
        if pending.len() > before {
            self.silent_frames = 0;
        } else {
            self.silent_frames += 1;
        }
        if self.silent_frames > self.frame_rate.saturating_mul(SILENT_SECONDS) {
            return Err(MediaError::Codec(format!(
                "encodeur {} muet depuis {SILENT_SECONDS} s",
                self.mft.name
            )));
        }
        Ok(())
    }

    /// Lit les événements en attente sans attendre, et les sorties
    /// annoncées.
    fn poll(
        &mut self,
        params: &mut ParameterSets,
        pending: &mut VecDeque<EncodedFrame>,
    ) -> Result<(), MediaError> {
        let events = self.read_events()?;
        self.need_input += events.need_input;
        for _ in 0..events.have_output {
            // Un changement de type est suivi d'une nouvelle lecture : deux
            // essais au plus, pour ne jamais tourner en rond.
            for _ in 0..2 {
                match process_output(&self.mft.transform)? {
                    Output::Sample(sample) => {
                        self.push(&sample, params, pending)?;
                        break;
                    }
                    Output::StreamChange => self.renegotiate()?,
                    Output::NeedMoreInput => break,
                }
            }
        }
        Ok(())
    }

    fn read_events(&self) -> Result<Events, MediaError> {
        let mut events = Events::default();
        let Some(generator) = &self.events else {
            return Ok(events);
        };
        loop {
            // SAFETY: lecture sans attente sur le générateur d'un MFT
            // vivant, dans le fil qui le possède.
            match unsafe { generator.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => {
                    // SAFETY: type d'un événement vivant.
                    let kind = unsafe { event.GetType() }.unwrap_or(0);
                    if kind == METransformNeedInput.0 as u32 {
                        events.need_input += 1;
                    } else if kind == METransformHaveOutput.0 as u32 {
                        events.have_output += 1;
                    }
                }
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(events),
                Err(error) => return Err(failed("GetEvent")(error)),
            }
        }
    }

    /// MFT synchrone : lit toutes les sorties prêtes.
    fn drain(
        &mut self,
        params: &mut ParameterSets,
        pending: &mut VecDeque<EncodedFrame>,
    ) -> Result<(), MediaError> {
        loop {
            match process_output(&self.mft.transform)? {
                Output::NeedMoreInput => return Ok(()),
                Output::StreamChange => self.renegotiate()?,
                Output::Sample(sample) => self.push(&sample, params, pending)?,
            }
        }
    }

    /// Le MFT a changé son type de sortie : on prend celui qu'il propose.
    fn renegotiate(&mut self) -> Result<(), MediaError> {
        // SAFETY: type proposé par le MFT, rendu tel quel.
        unsafe {
            let proposed = self
                .mft
                .transform
                .GetOutputAvailableType(0, 0)
                .map_err(failed("GetOutputAvailableType"))?;
            self.mft
                .transform
                .SetOutputType(0, &proposed, 0)
                .map_err(failed("SetOutputType"))
        }
    }

    /// Remet une sortie en forme et la range dans `pending`.
    fn push(
        &self,
        sample: &IMFSample,
        params: &mut ParameterSets,
        pending: &mut VecDeque<EncodedFrame>,
    ) -> Result<(), MediaError> {
        let (data, time) = sample_bytes(sample)?;
        let shaped = match h264::access_unit(&data, params) {
            Err(StreamError::MissingParameterSets) => {
                // SPS et PPS seulement dans l'en-tête de séquence du type.
                // SAFETY: lecture du type de sortie courant du MFT.
                let current = unsafe { self.mft.transform.GetOutputCurrentType(0) }
                    .map_err(failed("GetOutputCurrentType"))?;
                if let Some(header) = blob(&current, &MF_MT_MPEG_SEQUENCE_HEADER) {
                    params.remember(&header);
                }
                h264::access_unit(&data, params)
            }
            other => other,
        };
        let (bytes, kind) = shaped.map_err(|error| MediaError::Codec(error.to_string()))?;
        pending.push_back(EncodedFrame::new(bytes, kind, from_ticks(time))?);
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: plus aucun appel au MFT après ceci ; un MFT asynchrone est
        // arrêté (`IMFShutdown`), puis l'objet d'activation libère ses
        // ressources, comme le demande Media Foundation.
        unsafe {
            if self.events.is_some()
                && let Ok(shutdown) = self.mft.transform.cast::<IMFShutdown>()
            {
                let _ = shutdown.Shutdown();
            }
            let _ = self.mft.activate.ShutdownObject();
        }
    }
}
