//! Son du partage (F122), par ScreenCaptureKit : son de l'écran sans celui
//! de Disvoice (`excludesCurrentProcessAudio`), ou son de la seule
//! application de la fenêtre choisie (filtre du sélecteur). Stéréo 48 kHz
//! en `f32`, écrit dans le [`ShareAudioSink`].
//!
//! Un flux à part, sur la même sélection que l'image : le son démarre et
//! s'arrête indépendamment de l'image, comme le veulent les traits. Son
//! image (minuscule, deux par seconde) est ignorée.
//!
//! Notre rappel n'alloue pas et ne prend aucun verrou : liste de tampons sur
//! la pile, accès exclusif sans attente ([`Exclusive`]), tampon de
//! conversion fixe. Avant de l'appeler, `screencapturekit` prend un
//! `RwLock` en lecture et alloue (copie de la liste des rappels) : c'est
//! acceptable parce que ce rappel arrive sur une file dispatch du système,
//! pas sur un fil audio temps réel. Le temps réel est du côté de la lecture,
//! dans le [`ShareAudioSink`].
//!
//! Format : le flux demande du stéréo 48 kHz en `f32`. Un autre format
//! (qu'on ne connaît qu'au premier échantillon, donc pas au démarrage) est
//! journalisé une fois et ignoré : le partage continue sans son.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;

use disvoice_client_core::media::{MediaError, ShareAudioSink, ShareAudioSource};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescriptionGetStreamBasicDescription, CMBlockBuffer,
    CMSampleBuffer as RawSampleBuffer,
};
use screencapturekit::prelude::*;

use super::capture::{self, Running, Selection};
use super::exclusive::Exclusive;
use super::stereo::{self, Format};

/// Images stéréo converties par passe (tampon sur la pile).
const CHUNK_FRAMES: usize = 512;

/// Taille de l'image du flux du son, qui n'est pas lue.
const IGNORED_SIDE: u32 = 64;

/// Rythme demandé pour l'image du flux du son, qui n'est pas lue : le plus
/// bas ; [`capture::frame_interval`] en laisse passer deux par seconde.
const IGNORED_RATE: u32 = 1;

/// Source du son du partage. Lâcher la source arrête son flux.
pub(crate) struct MacShareAudio {
    selection: Arc<Selection>,
    stream: Option<Running>,
}

impl MacShareAudio {
    pub(crate) fn new(selection: Arc<Selection>) -> Self {
        Self {
            selection,
            stream: None,
        }
    }
}

impl ShareAudioSource for MacShareAudio {
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError> {
        // Un seul flux à la fois : l'ancien s'arrête avant le nouveau.
        self.stream = None;
        let config = SCStreamConfiguration::new()
            .with_width(IGNORED_SIDE)
            .with_height(IGNORED_SIDE)
            .with_minimum_frame_interval(&capture::frame_interval(IGNORED_RATE))
            .with_captures_audio(true)
            .with_excludes_current_process_audio(true)
            .with_sample_rate(stereo::SAMPLE_RATE as i32)
            .with_channel_count(2);
        let writer = Exclusive::new(Writer {
            sink,
            scratch: [0.0; CHUNK_FRAMES * 2],
            refused: false,
        });
        let outputs = move |stream: &mut SCStream| {
            stream.add_output_handler(
                move |sample: CMSampleBuffer, _| {
                    writer.try_with(|writer| writer.write(&sample));
                },
                SCStreamOutputType::Audio,
            )?;
            // Sans sortie image, ScreenCaptureKit se plaint à chaque image.
            stream.add_output_handler(|_: CMSampleBuffer, _| {}, SCStreamOutputType::Screen)?;
            Ok(())
        };
        // L'arrêt de la source se dit par le flux de l'image.
        let running = Running::start(&self.selection, &config, "du son", outputs, || {})?;
        self.stream = Some(running);
        Ok(())
    }
}

/// Liste de tampons sur la pile, assez grande pour [`stereo::MAX_CHANNELS`]
/// canaux séparés (`AudioBufferList` déclare un seul tampon, les suivants
/// sont à la suite en mémoire).
#[repr(C)]
struct BufferList {
    list: AudioBufferList,
    more: [AudioBuffer; stereo::MAX_CHANNELS as usize - 1],
}

impl BufferList {
    fn empty() -> Self {
        let empty = AudioBuffer {
            mNumberChannels: 0,
            mDataByteSize: 0,
            mData: std::ptr::null_mut(),
        };
        Self {
            list: AudioBufferList {
                mNumberBuffers: 0,
                mBuffers: [empty],
            },
            more: [empty; stereo::MAX_CHANNELS as usize - 1],
        }
    }

    /// Remplit la liste avec les tampons de l'échantillon ; rend le bloc
    /// qui porte les données (retenu), à garder tant qu'on les lit.
    fn fill(&mut self, sample: &RawSampleBuffer) -> Option<CFRetained<CMBlockBuffer>> {
        // Pointeur tiré de toute la structure, pas du seul premier champ :
        // CoreMedia écrit aussi dans `more`.
        let list = std::ptr::from_mut(self).cast::<AudioBufferList>();
        let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
        // SAFETY: `list` pointe sur `size_of::<Self>()` octets inscriptibles,
        // sur la pile, disposés comme une `AudioBufferList` de
        // `MAX_CHANNELS` tampons (`repr(C)`) ; `block` reçoit un bloc
        // retenu (+1). Les deux `None` désignent l'allocateur par défaut,
        // dont CoreMedia ne se sert que s'il doit rendre contiguës des
        // données qui ne le sont pas ; sinon il retient le bloc existant.
        let status = unsafe {
            sample.audio_buffer_list_with_retained_block_buffer(
                std::ptr::null_mut(),
                list,
                size_of::<Self>(),
                None,
                None,
                0,
                &mut block,
            )
        };
        // SAFETY: bloc rendu retenu (+1) par l'appel ci-dessus, relâché par
        // `CFRetained` (sans allocation : l'échantillon le retient aussi).
        let block = NonNull::new(block).map(|block| unsafe { CFRetained::from_raw(block) });
        block.filter(|_| status == 0)
    }
}

/// Ce que le rappel du son possède.
struct Writer {
    sink: ShareAudioSink,
    scratch: [f32; CHUNK_FRAMES * 2],
    /// Un format refusé a déjà été journalisé.
    refused: bool,
}

impl Writer {
    /// Copie un échantillon de son dans le tampon du partage.
    fn write(&mut self, sample: &CMSampleBuffer) {
        let raw = sample.as_ptr().cast::<RawSampleBuffer>();
        // SAFETY: l'échantillon est retenu par `sample` pendant tout l'appel.
        let Some(raw) = (unsafe { raw.as_ref() }) else {
            return;
        };
        let Some(format) = format_of(raw) else {
            return;
        };
        let Some(layout) = stereo::layout(format) else {
            if !self.refused {
                // Une seule fois : le partage continue sans son (F122).
                self.refused = true;
                tracing::warn!("son du partage ignoré, format non pris en charge : {format:?}");
            }
            return;
        };
        let mut list = BufferList::empty();
        // Gardé jusqu'à la fin : les tampons de `list` pointent dedans.
        let Some(_block) = list.fill(raw) else {
            return;
        };
        let count = (list.list.mNumberBuffers as usize).min(stereo::MAX_CHANNELS as usize);
        let entries = std::iter::once(&list.list.mBuffers[0]).chain(list.more.iter());
        let mut buffers: [&[f32]; 2] = [&[], &[]];
        for (slot, entry) in buffers.iter_mut().zip(entries.take(count.min(2))) {
            *slot = samples(entry);
        }
        let used = &buffers[..count.min(2)];
        let mut start = 0;
        loop {
            let written = stereo::fill_stereo(layout, used, start, &mut self.scratch);
            if written == 0 {
                break;
            }
            self.sink.write(&self.scratch[..written * 2]);
            start += written;
        }
    }
}

/// Format du son d'un échantillon ; `None` s'il n'en décrit pas.
fn format_of(sample: &RawSampleBuffer) -> Option<Format> {
    // SAFETY: lecture sur un échantillon vivant ; la description rendue est
    // retenue (compteur atomique, sans allocation).
    let format = unsafe { sample.format_description() }?;
    // SAFETY: description vivante (retenue ci-dessus) ; le pointeur rendu est
    // nul (pas du son) ou valide tant que `format` vit, ici toute la
    // fonction.
    let description =
        unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref() }?;
    Some(Format {
        sample_rate: description.mSampleRate,
        format_id: description.mFormatID,
        flags: description.mFormatFlags,
        bits_per_channel: description.mBitsPerChannel,
        channels: description.mChannelsPerFrame,
    })
}

/// Échantillons `f32` d'un tampon ; vide s'il est nul ou mal aligné.
fn samples(buffer: &AudioBuffer) -> &[f32] {
    let data = buffer.mData.cast::<f32>().cast_const();
    let aligned = !data.is_null() && data.cast::<c_void>().align_offset(align_of::<f32>()) == 0;
    if !aligned {
        return &[];
    }
    let len = buffer.mDataByteSize as usize / size_of::<f32>();
    // SAFETY: `mData` pointe sur `mDataByteSize` octets du bloc retenu par
    // l'appelant pendant toute la durée d'utilisation, alignés pour `f32`.
    unsafe { std::slice::from_raw_parts(data, len) }
}
