//! Activation of the per-process loopback audio client
//! (`ActivateAudioInterfaceAsync` on `VAD\Process_Loopback`).
//!
//! Data ownership: the `PROPVARIANT` passed to the system points (as
//! `VT_BLOB`) to our parameters, which do not belong to it. Yet
//! `windows` 0.62.2 frees a `PROPVARIANT` on `Drop` (`PropVariantClear`),
//! which would free the blob through `CoTaskMemFree` while it is in a
//! `Box` of ours: double free (the defect found in the T21
//! prototype). The `PROPVARIANT` is therefore wrapped in `ManuallyDrop` and never
//! cleared; only our two `Box`es are freed, and only when the system
//! has finished reading them (answer received). Without an answer, they are left
//! leaked (the system might still read them).

use std::mem::ManuallyDrop;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use disvoice_client_core::media::MediaError;
use windows::Win32::Media::Audio::{
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioClient, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
};
use windows::Win32::System::Com::BLOB;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, IUnknown, Interface as _};

use super::super::com::failed;
use super::Loopback;

/// Maximum wait for the system's answer.
const ACTIVATION_WAIT: Duration = Duration::from_secs(5);

/// Activation completion callback: notifies the thread that is waiting. Agile (by
/// default with `#[implement]`), as `ActivateAudioInterfaceAsync` requires.
#[windows_core::implement(IActivateAudioInterfaceCompletionHandler)]
struct Completion {
    done: SyncSender<()>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
    fn ActivateCompleted(
        &self,
        _operation: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows_core::Result<()> {
        let _ = self.done.try_send(());
        Ok(())
    }
}

fn parameters(loopback: Loopback) -> AUDIOCLIENT_ACTIVATION_PARAMS {
    let (pid, mode) = match loopback {
        Loopback::IncludeTree(pid) => (pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
        Loopback::ExcludeTree(pid) => (pid, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE),
    };
    AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: mode,
            },
        },
    }
}

/// `PROPVARIANT` as `VT_BLOB` that points to `params`, without giving it
/// ownership: `params` must live longer than it, and it is
/// never cleared (`ManuallyDrop`, see the module comment).
fn blob_of(params: &AUDIOCLIENT_ACTIVATION_PARAMS) -> Box<ManuallyDrop<PROPVARIANT>> {
    let mut prop = Box::new(ManuallyDrop::new(PROPVARIANT::default()));
    // SAFETY: new PROPVARIANT (VT_EMPTY) changed to VT_BLOB of the exact
    // size of `params`; only the blob union is written.
    unsafe {
        let inner = &mut *prop.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: std::ptr::from_ref(params).cast_mut().cast(),
        };
    }
    prop
}

/// Audio client returned by a completed activation.
fn activation_result(
    operation: &IActivateAudioInterfaceAsyncOperation,
) -> Result<IAudioClient, MediaError> {
    let mut result = HRESULT(0);
    let mut unknown: Option<IUnknown> = None;
    // SAFETY: the operation is complete (callback received); local outputs.
    unsafe { operation.GetActivateResult(&mut result, &mut unknown) }
        .map_err(failed("GetActivateResult"))?;
    result
        .ok()
        .map_err(|error| MediaError::Unavailable(format!("bouclage par processus : {error}")))?;
    unknown
        .ok_or_else(|| MediaError::Unavailable("bouclage par processus : rien rendu".into()))?
        .cast::<IAudioClient>()
        .map_err(failed("IAudioClient"))
}

/// Audio client of the `loopback` loopback, not yet initialised. To call
/// from a thread that entered the multithreaded COM apartment.
pub(super) fn activate(loopback: Loopback) -> Result<IAudioClient, MediaError> {
    let params = Box::new(parameters(loopback));
    let prop = blob_of(&params);
    let (done, completed) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Completion { done }.into();
    // SAFETY: asynchronous activation; `params` and `prop` live until the
    // answer (awaited below), or forever without an answer.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const **prop),
            &handler,
        )
    }
    .map_err(|error| MediaError::Unavailable(format!("bouclage par processus : {error}")))?;
    if completed.recv_timeout(ACTIVATION_WAIT).is_err() {
        Box::leak(params);
        Box::leak(prop);
        return Err(MediaError::Unavailable(
            "bouclage par processus : pas de réponse en 5 s".into(),
        ));
    }
    let client = activation_result(&operation);
    // The system has finished reading the parameters: `prop` then `params` are
    // freed here (the PROPVARIANT without `PropVariantClear`).
    drop(prop);
    drop(params);
    client
}
