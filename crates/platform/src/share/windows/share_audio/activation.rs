//! Activation du client audio du bouclage par processus
//! (`ActivateAudioInterfaceAsync` sur `VAD\Process_Loopback`).
//!
//! Propriété des données : le `PROPVARIANT` passé au système pointe (en
//! `VT_BLOB`) sur nos paramètres, qui ne lui appartiennent pas. Or
//! `windows` 0.62.2 libère un `PROPVARIANT` au `Drop` (`PropVariantClear`),
//! ce qui libérerait le blob par `CoTaskMemFree` alors qu'il est dans un
//! `Box` à nous : double libération (le défaut trouvé dans le prototype
//! T21). Le `PROPVARIANT` est donc enveloppé dans `ManuallyDrop` et jamais
//! vidé ; seuls nos deux `Box` sont libérés, et seulement quand le système
//! a fini de les lire (réponse reçue). Sans réponse, ils sont laissés en
//! fuite (le système pourrait encore les lire).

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

/// Attente maximale de la réponse du système.
const ACTIVATION_WAIT: Duration = Duration::from_secs(5);

/// Rappel de fin d'activation : prévient le fil qui attend. Agile (par
/// défaut avec `#[implement]`), comme l'exige `ActivateAudioInterfaceAsync`.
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

/// `PROPVARIANT` en `VT_BLOB` qui pointe sur `params`, sans lui en donner
/// la propriété : `params` doit vivre plus longtemps que lui, et il n'est
/// jamais vidé (`ManuallyDrop`, voir le commentaire du module).
fn blob_of(params: &AUDIOCLIENT_ACTIVATION_PARAMS) -> Box<ManuallyDrop<PROPVARIANT>> {
    let mut prop = Box::new(ManuallyDrop::new(PROPVARIANT::default()));
    // SAFETY: PROPVARIANT neuf (VT_EMPTY) changé en VT_BLOB de la taille
    // exacte de `params` ; seule l'union du blob est écrite.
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

/// Client audio rendu par une activation terminée.
fn activation_result(
    operation: &IActivateAudioInterfaceAsyncOperation,
) -> Result<IAudioClient, MediaError> {
    let mut result = HRESULT(0);
    let mut unknown: Option<IUnknown> = None;
    // SAFETY: l'opération est terminée (rappel reçu) ; sorties locales.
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

/// Client audio du bouclage `loopback`, pas encore initialisé. À appeler
/// depuis un fil entré dans l'appartement COM multithread.
pub(super) fn activate(loopback: Loopback) -> Result<IAudioClient, MediaError> {
    let params = Box::new(parameters(loopback));
    let prop = blob_of(&params);
    let (done, completed) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Completion { done }.into();
    // SAFETY: activation asynchrone ; `params` et `prop` vivent jusqu'à la
    // réponse (attendue ci-dessous), ou pour toujours sans réponse.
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
    // Le système a fini de lire les paramètres : `prop` puis `params` sont
    // libérés ici (le PROPVARIANT sans `PropVariantClear`).
    drop(prop);
    drop(params);
    client
}
