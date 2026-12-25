//! Is the sound of the player part of our process tree? What the screen
//! share leaves out (`EXCLUDE_TARGET_PROCESS_TREE`) and what it would keep:
//! only the loudest value of each is kept, no sound.
use std::mem::ManuallyDrop;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, IUnknown, Interface as _};

#[windows_core::implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(SyncSender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>) -> windows_core::Result<()> { let _ = self.0.try_send(()); Ok(()) }
}

/// Loudest sample over `seconds`, in dB of full scale; `ours`: this process
/// and its children, else everything but them.
fn peak(ours: bool, seconds: u64) -> Result<f64> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let params = Box::leak(Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: std::process::id(),
                ProcessLoopbackMode: if ours { PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } else { PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE },
            } },
        }));
        let prop = Box::leak(Box::new(ManuallyDrop::new(PROPVARIANT::default())));
        let inner = &mut *prop.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: std::ptr::from_mut(params).cast() };
        let (tx, rx) = sync_channel(1);
        let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&raw const **prop), &handler)?;
        rx.recv_timeout(Duration::from_secs(5)).context("no answer")?;
        let (mut code, mut unknown) = (HRESULT(0), None::<IUnknown>);
        op.GetActivateResult(&mut code, &mut unknown)?;
        code.ok()?;
        let client: IAudioClient = unknown.context("nothing given")?.cast()?;
        let wave = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 192000, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 2_000_000, 0, &wave, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (start, mut top) = (Instant::now(), 0i32);
        while start.elapsed() < Duration::from_secs(seconds) {
            std::thread::sleep(Duration::from_millis(10));
            while capture.GetNextPacketSize().unwrap_or(0) > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    for s in std::slice::from_raw_parts(data.cast::<i16>(), frames as usize * 2) { top = top.max((*s as i32).abs()); }
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        let _ = client.Stop();
        Ok(20. * (top.max(1) as f64 / 32768.).log10())
    }
}

/// Both at once: ours, then the rest of the system.
pub fn listen(seconds: u64) -> String {
    let rest = std::thread::spawn(move || peak(false, seconds));
    let say = |r: Result<f64>| r.map_or_else(|e| format!("échec ({e:#})"), |v| format!("{v:.0} dB"));
    let ours = say(peak(true, seconds));
    format!("Disvoice et ses enfants : {ours} ; tout le reste : {}", rest.join().map_or("échec".into(), say))
}
