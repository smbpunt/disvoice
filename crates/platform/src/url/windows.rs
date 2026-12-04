//! Liens sous Windows : inscription du schéma dans le registre de
//! l'utilisateur, instance unique par mutex nommé, et liens passés d'une
//! seconde instance à la première par un canal nommé.
//!
//! Mutex et canal portent la clé du dossier de données : deux clients
//! lancés avec deux dossiers (`--data-dir`) restent deux instances. Le
//! canal est local à la session (son nom porte son numéro), refuse les
//! clients distants, et sa DACL explicite ne laisse l'accès qu'à
//! l'utilisateur qui l'a créé. Il est créé avec
//! `FILE_FLAG_FIRST_PIPE_INSTANCE` : un autre processus qui l'aurait pris
//! avant ne reçoit pas les liens à notre place sans que ce soit dit. Un
//! client qui se connecte sans écrire est abandonné après `READ_WAIT`.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, E_ACCESSDENIED, ERROR_ALREADY_EXISTS, ERROR_IO_PENDING, ERROR_NO_DATA,
    ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcessToken,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{HSTRING, PWSTR};

use super::{Instance, MAX_MESSAGE, Received, UrlError, instance_key};

mod registry;

pub(super) use registry::register_scheme;

/// Attente maximale de la première instance (qui peut être en train de
/// démarrer).
const FORWARD_WAIT: Duration = Duration::from_secs(3);

/// Pause entre deux essais de connexion au canal.
const RETRY: Duration = Duration::from_millis(50);

/// Attente maximale du message d'un client connecté, en millisecondes.
const READ_WAIT: u32 = 2000;

pub(super) fn system(error: impl std::fmt::Display) -> UrlError {
    UrlError::System(error.to_string())
}

/// Clé de l'instance : dossier de données, sans casse (chemins Windows).
fn key_of(data_dir: &Path) -> String {
    instance_key(data_dir.as_os_str().encode_wide())
}

/// Nom du canal, propre à la session de l'utilisateur et au dossier.
fn pipe_name(key: &str) -> Result<HSTRING, UrlError> {
    let mut session = 0;
    // SAFETY: lecture du numéro de session de ce processus.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.map_err(system)?;
    Ok(HSTRING::from(format!(
        "\\\\.\\pipe\\disvoice-{session}-{key}"
    )))
}

pub(super) fn claim_instance(
    link: Option<&str>,
    data_dir: &Path,
    deliver: impl Fn(Received) + Send + 'static,
) -> Result<Instance, UrlError> {
    let key = key_of(data_dir);
    let name = HSTRING::from(format!("Local\\Disvoice-{key}"));
    // SAFETY: mutex nommé ; s'il est à nous, son handle reste ouvert
    // jusqu'à la fin du processus (il marque la première instance).
    let first = unsafe {
        match CreateMutexW(None, false, &name) {
            Ok(mutex) if GetLastError() == ERROR_ALREADY_EXISTS => {
                let _ = CloseHandle(mutex);
                false
            }
            Ok(_) => true,
            // Mutex d'une première instance lancée en administrateur :
            // elle tourne, ce processus n'en est pas une autre.
            Err(error) if error.code() == E_ACCESSDENIED => false,
            Err(error) => return Err(system(error)),
        }
    };
    let pipe = pipe_name(&key)?;
    if !first {
        // Une première instance tourne : ce processus quitte même si elle
        // ne répond pas, plutôt que d'ouvrir un second client sur les
        // mêmes fichiers.
        if let Err(error) = forward(&pipe, link) {
            tracing::warn!("lien non transmis à l'instance déjà lancée : {error}");
        }
        return Ok(Instance::Forwarded);
    }
    let server = create_pipe(&pipe)?;
    std::thread::Builder::new()
        .name("disvoice-liens".to_owned())
        .spawn(move || serve(server, &deliver))
        .map_err(system)?;
    Ok(Instance::Primary)
}

/// Poignée du système, fermée à la fin.
struct Owned(HANDLE);

// SAFETY: une poignée de canal ou d'événement s'utilise depuis n'importe
// quel fil ; seul le fil d'écoute s'en sert ensuite.
unsafe impl Send for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par ce module, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Descripteur de sécurité alloué par le système, libéré à la fin.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: descripteur alloué par
        // `ConvertStringSecurityDescriptorToSecurityDescriptorW`, libéré une
        // seule fois par `LocalFree`.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// SID de l'utilisateur de ce processus, en texte (`S-1-5-…`).
fn user_sid() -> Result<String, UrlError> {
    let mut token = HANDLE::default();
    // SAFETY: jeton de ce processus, ouvert en lecture puis fermé.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.map_err(system)?;
    let token = Owned(token);
    let mut length = 0u32;
    // SAFETY: premier appel sans tampon, pour la taille ; l'erreur
    // « tampon trop petit » est attendue.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut length) };
    // Tampon aligné sur 8 octets pour `TOKEN_USER`.
    let mut buffer = vec![0u64; usize::try_from(length).map_err(system)?.div_ceil(8)];
    // SAFETY: tampon de `length` octets au moins, aligné, valide pendant
    // l'appel.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            length,
            &mut length,
        )
    }
    .map_err(system)?;
    // SAFETY: le système a écrit un `TOKEN_USER` au début du tampon, dont
    // le SID pointe dans ce même tampon, vivant pendant la conversion.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text = PWSTR::null();
    // SAFETY: SID valide ; la chaîne rendue est allouée par le système,
    // copiée puis libérée par `LocalFree`.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).map_err(system)?;
        let copied = text.to_string().map_err(system);
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        copied
    }
}

/// DACL protégée qui ne donne l'accès qu'à l'utilisateur de ce processus.
fn owner_only() -> Result<Descriptor, UrlError> {
    let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", user_sid()?));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: chaîne SDDL terminée par zéro ; le descripteur rendu est
    // libéré par `Descriptor`.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(system)?;
    Ok(Descriptor(descriptor))
}

fn create_pipe(name: &HSTRING) -> Result<Owned, UrlError> {
    let descriptor = owner_only()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: création du canal en lecture seule, une instance, entrées
    // et sorties asynchrones (pour borner l'attente d'un message) ; le nom
    // et le descripteur vivent pendant l'appel.
    let handle = unsafe {
        CreateNamedPipeW(
            name,
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            MAX_MESSAGE as u32,
            0,
            Some(&attributes),
        )
    };
    if handle.is_invalid() {
        // SAFETY: lecture de l'erreur de l'appel précédent, sur ce fil.
        let error = unsafe { GetLastError() };
        return Err(system(format!("canal des liens indisponible ({error:?})")));
    }
    Ok(Owned(handle))
}

/// Attend les secondes instances, une à la fois, et transmet ce qu'elles
/// envoient.
fn serve(pipe: Owned, deliver: &impl Fn(Received)) {
    // SAFETY: événement à réinitialisation manuelle, sans nom.
    let event = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(event) => Owned(event),
        Err(error) => {
            tracing::warn!("canal des liens : {error}");
            return;
        }
    };
    loop {
        match connect(&pipe, &event) {
            Ok(()) => {}
            // Client venu et reparti avant l'attente : on recommence.
            Err(error) if error.code() == ERROR_NO_DATA.to_hresult() => {
                // SAFETY: remet le canal en attente d'un nouveau client.
                let _ = unsafe { DisconnectNamedPipe(pipe.0) };
                continue;
            }
            Err(error) => {
                tracing::warn!("canal des liens arrêté : {error}");
                return;
            }
        }
        let message = read_message(&pipe, &event);
        // SAFETY: fin de la connexion du client, le canal reste ouvert.
        let _ = unsafe { DisconnectNamedPipe(pipe.0) };
        deliver(if message.is_empty() {
            Received::Activate
        } else {
            Received::Link(message)
        });
    }
}

/// Attend un client. Un client arrivé entre la création et l'attente
/// donne `ERROR_PIPE_CONNECTED`, qui vaut connexion.
fn connect(pipe: &Owned, event: &Owned) -> windows::core::Result<()> {
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    // SAFETY: `overlapped` vit jusqu'à la fin de l'opération : on attend
    // son achèvement avant de quitter la fonction.
    unsafe {
        match ConnectNamedPipe(pipe.0, Some(&mut overlapped)) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
            Err(error) if error.code() == ERROR_IO_PENDING.to_hresult() => {
                let _ = WaitForSingleObject(event.0, INFINITE);
                let mut done = 0;
                GetOverlappedResult(pipe.0, &overlapped, &mut done, false)
            }
            Err(error) => Err(error),
        }
    }
}

/// Lit le message d'un client, `MAX_MESSAGE` octets au plus, en
/// `READ_WAIT` au plus par lecture.
fn read_message(pipe: &Owned, event: &Owned) -> String {
    let mut message = Vec::with_capacity(MAX_MESSAGE);
    let mut buffer = [0u8; 512];
    while message.len() < MAX_MESSAGE {
        let Some(read) = read_some(pipe, event, &mut buffer) else {
            break;
        };
        let room = MAX_MESSAGE - message.len();
        message.extend_from_slice(&buffer[..read.min(room)]);
    }
    String::from_utf8_lossy(&message).into_owned()
}

/// Une lecture, bornée dans le temps ; `None` à la fin du message, en cas
/// d'erreur ou d'attente dépassée (la lecture est alors annulée).
fn read_some(pipe: &Owned, event: &Owned, buffer: &mut [u8]) -> Option<usize> {
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    let mut read = 0u32;
    // SAFETY: tampon et `overlapped` vivent jusqu'à la fin de l'opération :
    // achevée, ou annulée puis attendue, avant de quitter la fonction.
    unsafe {
        if let Err(error) = ReadFile(pipe.0, Some(buffer), None, Some(&mut overlapped))
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        if GetOverlappedResultEx(pipe.0, &overlapped, &mut read, READ_WAIT, false).is_err() {
            // Attente dépassée (client muet) ou erreur : lecture annulée.
            let _ = CancelIoEx(pipe.0, Some(&overlapped));
            let _ = GetOverlappedResult(pipe.0, &overlapped, &mut read, true);
            return None;
        }
    }
    let read = usize::try_from(read).ok()?.min(buffer.len());
    (read > 0).then_some(read)
}

/// Passe le lien (ou l'ordre de passer au premier plan) à la première
/// instance.
fn forward(name: &HSTRING, link: Option<&str>) -> Result<(), UrlError> {
    // SAFETY: autorise la première instance, quelle qu'elle soit, à passer
    // au premier plan : ce processus vient d'un geste de l'utilisateur.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let deadline = Instant::now() + FORWARD_WAIT;
    let client = loop {
        // SAFETY: ouverture du canal en écriture ; nom terminé par zéro.
        let opened = unsafe {
            CreateFileW(
                name,
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        };
        match opened {
            Ok(handle) => break Owned(handle),
            // Première instance en train de démarrer, ou occupée avec une
            // autre seconde instance : on réessaie.
            Err(_) if Instant::now() < deadline => std::thread::sleep(RETRY),
            Err(error) => return Err(system(error)),
        }
    };
    let bytes = link.unwrap_or_default().as_bytes();
    let bytes = &bytes[..bytes.len().min(MAX_MESSAGE)];
    let mut written = 0u32;
    // SAFETY: poignée ouverte ci-dessus, fermée par `Owned` ; tampon valide
    // pendant l'appel synchrone.
    unsafe { WriteFile(client.0, Some(bytes), Some(&mut written), None) }.map_err(system)
}
