//! Links on Windows: scheme registration in the user's registry,
//! single instance through a named mutex, and links passed from a
//! second instance to the first through a named pipe.
//!
//! The mutex and the pipe carry the data folder's key: two clients
//! launched with two folders (`--data-dir`) remain two instances. The
//! pipe is local to the session (its name carries its number), refuses remote
//! clients, and its explicit DACL only grants access to the
//! user who created it. It is created with
//! `FILE_FLAG_FIRST_PIPE_INSTANCE`: another process that had taken it
//! before does not receive the links in our place without it being noticed. A
//! client that connects without writing is dropped after `READ_WAIT`.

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

/// Maximum wait for the first instance (which may be in the middle of
/// starting up).
const FORWARD_WAIT: Duration = Duration::from_secs(3);

/// Pause between two pipe connection attempts.
const RETRY: Duration = Duration::from_millis(50);

/// Maximum wait for a connected client's message, in milliseconds.
const READ_WAIT: u32 = 2000;

pub(super) fn system(error: impl std::fmt::Display) -> UrlError {
    UrlError::System(error.to_string())
}

/// Instance key: data folder, case-insensitive (Windows paths).
fn key_of(data_dir: &Path) -> String {
    instance_key(data_dir.as_os_str().encode_wide())
}

/// Pipe name, specific to the user's session and to the folder.
fn pipe_name(key: &str) -> Result<HSTRING, UrlError> {
    let mut session = 0;
    // SAFETY: reading this process's session number.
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
    // SAFETY: named mutex; if it is ours, its handle stays open
    // until the process ends (it marks the first instance).
    let first = unsafe {
        match CreateMutexW(None, false, &name) {
            Ok(mutex) if GetLastError() == ERROR_ALREADY_EXISTS => {
                let _ = CloseHandle(mutex);
                false
            }
            Ok(_) => true,
            // Mutex of a first instance launched as administrator:
            // it is running, this process is not another one.
            Err(error) if error.code() == E_ACCESSDENIED => false,
            Err(error) => return Err(system(error)),
        }
    };
    let pipe = pipe_name(&key)?;
    if !first {
        // A first instance is running: this process quits even if it
        // does not answer, rather than opening a second client on the
        // same files.
        if let Err(error) = forward(&pipe, link) {
            tracing::warn!("link not passed to the instance already running: {error}");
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

/// System handle, closed at the end.
struct Owned(HANDLE);

// SAFETY: a pipe or event handle can be used from any
// thread; only the listening thread uses it afterwards.
unsafe impl Send for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: handle opened by this module, closed only once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Security descriptor allocated by the system, freed at the end.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: descriptor allocated by
        // `ConvertStringSecurityDescriptorToSecurityDescriptorW`, freed
        // only once by `LocalFree`.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// SID of this process's user, as text (`S-1-5-…`).
fn user_sid() -> Result<String, UrlError> {
    let mut token = HANDLE::default();
    // SAFETY: this process's token, opened for reading then closed.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.map_err(system)?;
    let token = Owned(token);
    let mut length = 0u32;
    // SAFETY: first call without a buffer, for the size; the
    // "buffer too small" error is expected.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut length) };
    // Buffer aligned to 8 bytes for `TOKEN_USER`.
    let mut buffer = vec![0u64; usize::try_from(length).map_err(system)?.div_ceil(8)];
    // SAFETY: buffer of at least `length` bytes, aligned, valid during
    // the call.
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
    // SAFETY: the system wrote a `TOKEN_USER` at the start of the buffer, whose
    // SID points into that same buffer, alive during the conversion.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text = PWSTR::null();
    // SAFETY: valid SID; the returned string is allocated by the system,
    // copied then freed by `LocalFree`.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).map_err(system)?;
        let copied = text.to_string().map_err(system);
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        copied
    }
}

/// Protected DACL that only grants access to this process's user.
fn owner_only() -> Result<Descriptor, UrlError> {
    let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", user_sid()?));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: zero-terminated SDDL string; the returned descriptor is
    // freed by `Descriptor`.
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
    // SAFETY: pipe created read-only, one instance, asynchronous inputs
    // and outputs (to bound the wait for a message); the name
    // and the descriptor live during the call.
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
        // SAFETY: reading the error of the previous call, on this thread.
        let error = unsafe { GetLastError() };
        return Err(system(format!("link pipe unavailable ({error:?})")));
    }
    Ok(Owned(handle))
}

/// Waits for second instances, one at a time, and passes on what they
/// send.
fn serve(pipe: Owned, deliver: &impl Fn(Received)) {
    // SAFETY: manual-reset event, unnamed.
    let event = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(event) => Owned(event),
        Err(error) => {
            tracing::warn!("link pipe: {error}");
            return;
        }
    };
    loop {
        match connect(&pipe, &event) {
            Ok(()) => {}
            // Client came and went before the wait: start over.
            Err(error) if error.code() == ERROR_NO_DATA.to_hresult() => {
                // SAFETY: puts the pipe back to waiting for a new client.
                let _ = unsafe { DisconnectNamedPipe(pipe.0) };
                continue;
            }
            Err(error) => {
                tracing::warn!("link pipe stopped: {error}");
                return;
            }
        }
        let message = read_message(&pipe, &event);
        // SAFETY: end of the client's connection, the pipe stays open.
        let _ = unsafe { DisconnectNamedPipe(pipe.0) };
        deliver(if message.is_empty() {
            Received::Activate
        } else {
            Received::Link(message)
        });
    }
}

/// Waits for a client. A client that arrived between creation and the wait
/// gives `ERROR_PIPE_CONNECTED`, which counts as a connection.
fn connect(pipe: &Owned, event: &Owned) -> windows::core::Result<()> {
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    // SAFETY: `overlapped` lives until the end of the operation: we wait for
    // its completion before leaving the function.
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

/// Reads a client's message, `MAX_MESSAGE` bytes at most, in
/// `READ_WAIT` at most per read.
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

/// A read, bounded in time; `None` at the end of the message, on
/// error or on timeout (the read is then cancelled).
fn read_some(pipe: &Owned, event: &Owned, buffer: &mut [u8]) -> Option<usize> {
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    let mut read = 0u32;
    // SAFETY: buffer and `overlapped` live until the end of the operation:
    // completed, or cancelled then waited for, before leaving the function.
    unsafe {
        if let Err(error) = ReadFile(pipe.0, Some(buffer), None, Some(&mut overlapped))
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        if GetOverlappedResultEx(pipe.0, &overlapped, &mut read, READ_WAIT, false).is_err() {
            // Timeout (silent client) or error: read cancelled.
            let _ = CancelIoEx(pipe.0, Some(&overlapped));
            let _ = GetOverlappedResult(pipe.0, &overlapped, &mut read, true);
            return None;
        }
    }
    let read = usize::try_from(read).ok()?.min(buffer.len());
    (read > 0).then_some(read)
}

/// Passes the link (or the order to come to the foreground) to the first
/// instance.
fn forward(name: &HSTRING, link: Option<&str>) -> Result<(), UrlError> {
    // SAFETY: allows the first instance, whichever it is, to come to the
    // foreground: this process comes from a user gesture.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let deadline = Instant::now() + FORWARD_WAIT;
    let client = loop {
        // SAFETY: opening the pipe for writing; zero-terminated name.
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
            // First instance starting up, or busy with another
            // second instance: try again.
            Err(_) if Instant::now() < deadline => std::thread::sleep(RETRY),
            Err(error) => return Err(system(error)),
        }
    };
    let bytes = link.unwrap_or_default().as_bytes();
    let bytes = &bytes[..bytes.len().min(MAX_MESSAGE)];
    let mut written = 0u32;
    // SAFETY: handle opened above, closed by `Owned`; buffer valid
    // during the synchronous call.
    unsafe { WriteFile(client.0, Some(bytes), Some(&mut written), None) }.map_err(system)
}
