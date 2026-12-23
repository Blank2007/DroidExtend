//! Windows Named Pipe transport: pipe naming, ACLs, peer verification and an
//! overlapped [`Transport`] implementation over raw Win32 calls.
//!
//! The crate deliberately avoids adding a `windows-sys` dependency: the few
//! Win32 entry points needed here are declared directly (the same style used
//! by `dx-shell`). The pipe is byte-mode, local-only (`PIPE_REJECT_REMOTE_CLIENTS`),
//! owned by the current user (explicit DACL granting only that user's SID) and
//! every accepted client is verified by process id -> token user SID.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::connection::Transport;
use crate::error::IpcError;
use crate::limits::IpcLimits;

type Handle = *mut c_void;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

// Access rights / flags.
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_NONE: u32 = 0;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
const PIPE_WAIT: u32 = 0x0000_0000;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
const PIPE_BUFFER_BYTES: u32 = 64 * 1024;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_PIPE_BUSY: u32 = 231;
const ERROR_PIPE_CONNECTED: u32 = 535;
const ERROR_IO_PENDING: u32 = 997;
const ERROR_SEM_TIMEOUT: u32 = 121;

const WAIT_OBJECT_0: u32 = 0;
const WAIT_OBJECT_0_PLUS_ONE: u32 = 1;
const WAIT_FAILED: u32 = 0xFFFF_FFFF;
const INFINITE: u32 = 0xFFFF_FFFF;

const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_USER_CLASS: u32 = 1;
const TOKEN_SESSION_ID_CLASS: u32 = 12;
const TOKEN_INTEGRITY_LEVEL_CLASS: u32 = 25;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const SDDL_REVISION_1: u32 = 1;

const PIPE_PREFIX: &str = r"\\.\pipe\";
const PIPE_BASE_NAME: &str = "DroidExtend.Engine";
const MAX_PIPE_NAME_CHARS: usize = 255;
const MAX_SUFFIX_CHARS: usize = 32;

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    h_event: Handle,
}

impl Default for Overlapped {
    fn default() -> Self {
        Self {
            internal: 0,
            internal_high: 0,
            offset: 0,
            offset_high: 0,
            h_event: ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct SecurityAttributes {
    n_length: u32,
    lp_security_descriptor: *mut c_void,
    b_inherit_handle: i32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *const SecurityAttributes,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: Handle,
    ) -> Handle;
    fn WaitNamedPipeW(lp_named_pipe_name: *const u16, n_time_out: u32) -> i32;
    fn CreateNamedPipeW(
        lp_name: *const u16,
        dw_open_mode: u32,
        dw_pipe_mode: u32,
        n_max_instances: u32,
        n_out_buffer_size: u32,
        n_in_buffer_size: u32,
        n_default_time_out: u32,
        lp_security_attributes: *const SecurityAttributes,
    ) -> Handle;
    fn ConnectNamedPipe(h_named_pipe: Handle, lp_overlapped: *mut Overlapped) -> i32;
    fn ReadFile(
        h_file: Handle,
        lp_buffer: *mut u8,
        n_number_of_bytes_to_read: u32,
        lp_number_of_bytes_read: *mut u32,
        lp_overlapped: *mut Overlapped,
    ) -> i32;
    fn WriteFile(
        h_file: Handle,
        lp_buffer: *const u8,
        n_number_of_bytes_to_write: u32,
        lp_number_of_bytes_written: *mut u32,
        lp_overlapped: *mut Overlapped,
    ) -> i32;
    fn GetOverlappedResult(
        h_file: Handle,
        lp_overlapped: *const Overlapped,
        lp_number_of_bytes_transferred: *mut u32,
        b_wait: i32,
    ) -> i32;
    fn CancelIoEx(h_file: Handle, lp_overlapped: *const Overlapped) -> i32;
    fn CloseHandle(h_object: Handle) -> i32;
    fn CreateEventW(
        lp_event_attributes: *const c_void,
        b_manual_reset: i32,
        b_initial_state: i32,
        lp_name: *const u16,
    ) -> Handle;
    fn ResetEvent(h_event: Handle) -> i32;
    fn SetEvent(h_event: Handle) -> i32;
    fn WaitForMultipleObjects(
        n_count: u32,
        lp_handles: *const Handle,
        b_wait_all: i32,
        dw_milliseconds: u32,
    ) -> u32;
    fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
    fn GetNamedPipeClientProcessId(h_named_pipe: Handle, client_process_id: *mut u32) -> i32;
    fn GetNamedPipeServerProcessId(h_named_pipe: Handle, server_process_id: *mut u32) -> i32;
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> Handle;
    fn GetCurrentProcess() -> Handle;
    fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(
        process_handle: Handle,
        desired_access: u32,
        token_handle: *mut Handle,
    ) -> i32;
    fn GetTokenInformation(
        token_handle: Handle,
        token_information_class: u32,
        token_information: *mut c_void,
        token_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
    fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        string_security_descriptor: *const u16,
        string_sd_revision: u32,
        security_descriptor: *mut *mut c_void,
        security_descriptor_size: *mut u32,
    ) -> i32;
    fn GetSidSubAuthorityCount(sid: *mut c_void) -> *mut u8;
    fn GetSidSubAuthority(sid: *mut c_void, sub_authority: u32) -> *mut u32;
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error() -> u32 {
    io::Error::last_os_error()
        .raw_os_error()
        .map_or(0, |code| code as u32)
}

fn io_error(context: &'static str, error: io::Error) -> IpcError {
    IpcError::Io {
        context,
        message: error.to_string(),
    }
}

/// Identity of the process on the other end of a pipe connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    /// Operating-system process id of the peer.
    pub pid: u32,
    /// String SID of the peer's token user (`S-1-5-...`).
    pub sid: String,
    /// Terminal-services session id of the peer token, when readable.
    pub session_id: Option<u32>,
    /// Integrity level RID of the peer token (e.g. 8192 medium, 12288 high), when readable.
    pub integrity_rid: Option<u32>,
    /// Whether the peer's user SID equals the current process user SID.
    pub same_user: bool,
}

impl PeerInfo {
    /// True when both peers run under the same user account.
    #[must_use]
    pub fn is_same_user(&self) -> bool {
        self.same_user
    }
}

/// Returns the string SID of the current process token user.
pub fn current_user_sid() -> Result<String, IpcError> {
    // SAFETY: GetCurrentProcess returns a pseudo handle that must not be closed.
    let mut token: Handle = ptr::null_mut();
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == 0 {
        return Err(io_error(
            "OpenProcessToken(current)",
            io::Error::last_os_error(),
        ));
    }
    let guard = HandleGuard(token);
    let sid = token_user_sid(guard.0)?;
    Ok(sid)
}

struct HandleGuard(Handle);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: the guard owns the handle.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn query_token_buffer(
    token: Handle,
    class: u32,
    context: &'static str,
) -> Result<Vec<u8>, IpcError> {
    let mut needed: u32 = 0;
    // First call discovers the required size; an insufficient-buffer error is expected.
    unsafe {
        GetTokenInformation(token, class, ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Err(io_error(context, io::Error::last_os_error()));
    }
    // u32 -> usize conversions are lossless on 32-bit and 64-bit Windows.
    let mut buffer = vec![0u8; needed as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            class,
            buffer.as_mut_ptr().cast::<c_void>(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(io_error(context, io::Error::last_os_error()));
    }
    Ok(buffer)
}

fn token_user_sid(token: Handle) -> Result<String, IpcError> {
    let buffer = query_token_buffer(token, TOKEN_USER_CLASS, "GetTokenInformation(TokenUser)")?;
    // TOKEN_USER starts with SID_AND_ATTRIBUTES { Sid: *mut c_void, Attributes: u32 };
    // the first pointer-sized field is the SID pointer.
    let sid = unsafe { *buffer.as_ptr().cast::<*mut c_void>() };
    if sid.is_null() {
        return Err(IpcError::PeerRejected("token user SID is null".into()));
    }
    let mut string_sid: *mut u16 = ptr::null_mut();
    let ok = unsafe { ConvertSidToStringSidW(sid, &mut string_sid) };
    if ok == 0 {
        return Err(io_error(
            "ConvertSidToStringSidW",
            io::Error::last_os_error(),
        ));
    }
    if string_sid.is_null() {
        return Err(IpcError::PeerRejected("empty SID string".into()));
    }
    let mut length = 0usize;
    unsafe {
        while *string_sid.add(length) != 0 {
            length += 1;
        }
    }
    let slice = unsafe { std::slice::from_raw_parts(string_sid, length) };
    let sid_string = String::from_utf16_lossy(slice);
    unsafe {
        LocalFree(string_sid.cast::<c_void>());
    }
    Ok(sid_string)
}

fn token_session_id(token: Handle) -> Option<u32> {
    let mut value: u32 = 0;
    let mut returned: u32 = 0;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TOKEN_SESSION_ID_CLASS,
            (&mut value as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
            &mut returned,
        )
    };
    if ok == 0 {
        None
    } else {
        Some(value)
    }
}

fn token_integrity_rid(token: Handle) -> Option<u32> {
    let buffer = query_token_buffer(
        token,
        TOKEN_INTEGRITY_LEVEL_CLASS,
        "GetTokenInformation(TokenIntegrityLevel)",
    )
    .ok()?;
    let sid = unsafe { *buffer.as_ptr().cast::<*mut c_void>() };
    if sid.is_null() {
        return None;
    }
    // TOKEN_MANDATORY_LABEL starts with SID_AND_ATTRIBUTES { Sid, Attributes }.
    // SAFETY: the SID is valid while `buffer` is alive.
    let count = unsafe { *GetSidSubAuthorityCount(sid) } as u32;
    if count == 0 {
        return None;
    }
    let rid = unsafe { *GetSidSubAuthority(sid, count - 1) };
    Some(rid)
}

fn query_peer(pid: u32, current_sid: &str) -> Result<PeerInfo, IpcError> {
    if pid == 0 {
        return Err(IpcError::PeerRejected(
            "peer process id is unavailable".into(),
        ));
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(IpcError::PeerRejected(format!(
            "cannot open peer process {pid}: {}",
            io::Error::last_os_error()
        )));
    }
    let process_guard = HandleGuard(process);
    let mut token: Handle = ptr::null_mut();
    let ok = unsafe { OpenProcessToken(process_guard.0, TOKEN_QUERY, &mut token) };
    if ok == 0 {
        return Err(IpcError::PeerRejected(format!(
            "cannot open peer token for process {pid}: {}",
            io::Error::last_os_error()
        )));
    }
    let token_guard = HandleGuard(token);
    let sid = token_user_sid(token_guard.0)?;
    let session_id = token_session_id(token_guard.0);
    let integrity_rid = token_integrity_rid(token_guard.0);
    Ok(PeerInfo {
        pid,
        same_user: sid.eq_ignore_ascii_case(current_sid),
        sid,
        session_id,
        integrity_rid,
    })
}

/// Verifies the client end of an accepted pipe connection.
///
/// Resolves `GetNamedPipeClientProcessId` and compares the client token's user
/// SID with the current process user SID. A peer running under another account
/// (or whose process cannot be queried) is rejected.
pub fn server_peer(handle: isize) -> Result<PeerInfo, IpcError> {
    let handle = handle as Handle;
    let mut pid: u32 = 0;
    let ok = unsafe { GetNamedPipeClientProcessId(handle, &mut pid) };
    if ok == 0 {
        return Err(io_error(
            "GetNamedPipeClientProcessId",
            io::Error::last_os_error(),
        ));
    }
    query_peer(pid, &current_user_sid()?)
}

/// Verifies the server end of a connected pipe.
pub fn client_peer(handle: isize) -> Result<PeerInfo, IpcError> {
    let handle = handle as Handle;
    let mut pid: u32 = 0;
    let ok = unsafe { GetNamedPipeServerProcessId(handle, &mut pid) };
    if ok == 0 {
        return Err(io_error(
            "GetNamedPipeServerProcessId",
            io::Error::last_os_error(),
        ));
    }
    query_peer(pid, &current_user_sid()?)
}

/// Returns the default pipe name for this user: `\\.\pipe\DroidExtend.Engine.<SID>`.
///
/// When the `DX_INSTANCE_SUFFIX` environment variable is set (letters, digits,
/// `-`, `_`; at most 32 characters) it is appended as `.<suffix>`, which lets
/// tests, preview builds or parallel installations use isolated endpoints.
pub fn default_pipe_name() -> Result<String, IpcError> {
    let sid = current_user_sid()?;
    let base = format!("{PIPE_PREFIX}{PIPE_BASE_NAME}.{sid}");
    match std::env::var("DX_INSTANCE_SUFFIX") {
        Ok(suffix) if !suffix.is_empty() => {
            validate_instance_suffix(&suffix)?;
            let name = format!("{base}.{suffix}");
            validate_pipe_name(&name)?;
            Ok(name)
        }
        _ => {
            validate_pipe_name(&base)?;
            Ok(base)
        }
    }
}

fn validate_instance_suffix(suffix: &str) -> Result<(), IpcError> {
    if suffix.len() > MAX_SUFFIX_CHARS
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(IpcError::InvalidConfig(format!(
            "DX_INSTANCE_SUFFIX must be 1..={MAX_SUFFIX_CHARS} ASCII letters, digits, '-' or '_'"
        )));
    }
    Ok(())
}

/// Validates that `name` is a local pipe path (`\\.\pipe\<name>`) with no
/// further separators and at most 255 characters.
pub fn validate_pipe_name(name: &str) -> Result<(), IpcError> {
    if !name.starts_with(PIPE_PREFIX) || name.chars().count() > MAX_PIPE_NAME_CHARS {
        return Err(IpcError::InvalidConfig(format!(
            "pipe name must start with {PIPE_PREFIX} and be at most {MAX_PIPE_NAME_CHARS} characters"
        )));
    }
    let tail = &name[PIPE_PREFIX.len()..];
    if tail.is_empty() || tail.contains(['\\', '/', '\0']) {
        return Err(IpcError::InvalidConfig(format!(
            "pipe name {PIPE_PREFIX}<name> must have a non-empty name without separators"
        )));
    }
    Ok(())
}

/// Duplex byte-mode pipe stream with overlapping-safe reads and writes.
///
/// Reads and writes are serialized internally (`read` may block in a reader
/// thread, `write_all` in callers); the handles use `FILE_FLAG_OVERLAPPED` so
/// [`Transport::shutdown`] can cancel in-flight I/O with `CancelIoEx`.
pub struct PipeStream {
    handle: Mutex<Option<Handle>>,
    read_event: Handle,
    write_event: Handle,
    read_lock: Mutex<()>,
    write_lock: Mutex<()>,
    closed: AtomicBool,
}

// SAFETY: all access to `handle` goes through `read`/`write_all`, which are
// serialized by `read_lock`/`write_lock`; `CancelIoEx`/`CloseHandle` are
// thread-safe Win32 calls. The handle is owned exclusively by this value.
unsafe impl Send for PipeStream {}
unsafe impl Sync for PipeStream {}

impl PipeStream {
    fn from_handle(handle: Handle) -> Result<Self, IpcError> {
        let read_event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if read_event.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                CloseHandle(handle);
            }
            return Err(io_error("CreateEventW(read)", error));
        }
        let write_event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if write_event.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                CloseHandle(read_event);
                CloseHandle(handle);
            }
            return Err(io_error("CreateEventW(write)", error));
        }
        Ok(Self {
            handle: Mutex::new(Some(handle)),
            read_event,
            write_event,
            read_lock: Mutex::new(()),
            write_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
        })
    }

    /// Raw pipe handle (used for peer queries); valid for the stream lifetime.
    #[must_use]
    pub fn raw_handle(&self) -> isize {
        self.handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .map_or(0, |handle| handle as isize)
    }

    fn live_handle(&self) -> io::Result<Handle> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "pipe stream is closed",
            ));
        }
        self.handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "pipe stream is closed"))
    }

    fn wait_overlapped(
        &self,
        handle: Handle,
        overlapped: &mut Overlapped,
        context: &'static str,
    ) -> io::Result<u32> {
        let mut transferred: u32 = 0;
        let ok = unsafe { GetOverlappedResult(handle, overlapped, &mut transferred, 1) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let _ = context;
        Ok(transferred)
    }
}

impl Transport for PipeStream {
    fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let _guard = self.read_lock.lock().unwrap_or_else(|p| p.into_inner());
        let handle = self.live_handle()?;
        unsafe {
            ResetEvent(self.read_event);
        }
        let mut overlapped = Overlapped {
            h_event: self.read_event,
            ..Overlapped::default()
        };
        let mut read: u32 = 0;
        let len = buffer.len().min(u32::MAX as usize) as u32;
        let ok = unsafe { ReadFile(handle, buffer.as_mut_ptr(), len, &mut read, &mut overlapped) };
        if ok != 0 {
            return Ok(read as usize);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error().map(|code| code as u32) != Some(ERROR_IO_PENDING) {
            return Err(error);
        }
        let transferred = self.wait_overlapped(handle, &mut overlapped, "ReadFile")?;
        Ok(transferred as usize)
    }

    fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|p| p.into_inner());
        let handle = self.live_handle()?;
        while !data.is_empty() {
            unsafe {
                ResetEvent(self.write_event);
            }
            let mut overlapped = Overlapped {
                h_event: self.write_event,
                ..Overlapped::default()
            };
            let mut written: u32 = 0;
            let len = data.len().min(u32::MAX as usize) as u32;
            let ok =
                unsafe { WriteFile(handle, data.as_ptr(), len, &mut written, &mut overlapped) };
            if ok != 0 {
                if written == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "pipe write made no progress",
                    ));
                }
                data = &data[written as usize..];
                continue;
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error().map(|code| code as u32) != Some(ERROR_IO_PENDING) {
                return Err(error);
            }
            let transferred = self.wait_overlapped(handle, &mut overlapped, "WriteFile")?;
            if transferred == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "pipe write made no progress",
                ));
            }
            data = &data[transferred as usize..];
        }
        Ok(())
    }

    fn shutdown(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let pending = *self.handle.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(handle) = pending {
            // Cancel in-flight I/O so a blocked reader/writer returns, then
            // close the handle under both I/O locks so the peer sees EOF.
            unsafe {
                CancelIoEx(handle, ptr::null());
            }
        }
        let _read = self.read_lock.lock().unwrap_or_else(|p| p.into_inner());
        let _write = self.write_lock.lock().unwrap_or_else(|p| p.into_inner());
        let handle = self.handle.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(handle) = handle {
            unsafe {
                CloseHandle(handle);
            }
        }
    }
}

impl Drop for PipeStream {
    fn drop(&mut self) {
        self.shutdown();
        unsafe {
            CloseHandle(self.read_event);
            CloseHandle(self.write_event);
        }
    }
}

fn create_security_descriptor(sid: &str) -> Result<(*mut c_void, Vec<u16>), IpcError> {
    // Protected DACL with a single full-access ACE for the current user's SID.
    let sddl = format!("D:P(A;;GA;;;{sid})");
    let wide_sddl = wide(&sddl);
    let mut descriptor: *mut c_void = ptr::null_mut();
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide_sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if ok == 0 || descriptor.is_null() {
        return Err(io_error(
            "ConvertStringSecurityDescriptorToSecurityDescriptorW",
            io::Error::last_os_error(),
        ));
    }
    Ok((descriptor, wide_sddl))
}

/// Listening end of one or more pipe instances bound to a pipe name.
pub struct PipeListener {
    pipe_name: String,
    pipe_name_wide: Vec<u16>,
    sid: String,
    limits: IpcLimits,
    stop_event: Handle,
    first_instance: Mutex<Option<Handle>>,
}

// SAFETY: handles are Win32 kernel objects used only through thread-safe APIs.
unsafe impl Send for PipeListener {}
unsafe impl Sync for PipeListener {}

impl PipeListener {
    /// Validates `pipe_name`/`limits`, verifies the current user and creates
    /// the first pipe instance so that the name exists as soon as `bind`
    /// returns. Fails when another process already owns the pipe name.
    pub fn bind(pipe_name: &str, limits: IpcLimits) -> Result<Self, IpcError> {
        validate_pipe_name(pipe_name)?;
        limits.validate()?;
        let sid = current_user_sid()?;
        let stop_event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if stop_event.is_null() {
            return Err(io_error("CreateEventW(stop)", io::Error::last_os_error()));
        }
        let listener = Self {
            pipe_name: pipe_name.to_owned(),
            pipe_name_wide: wide(pipe_name),
            sid,
            limits,
            stop_event,
            first_instance: Mutex::new(None),
        };
        match listener.create_instance(true) {
            Ok(handle) => {
                *listener
                    .first_instance
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = Some(handle);
                Ok(listener)
            }
            Err(error) => {
                unsafe {
                    CloseHandle(listener.stop_event);
                }
                std::mem::forget(listener);
                Err(error)
            }
        }
    }

    /// Configured pipe name.
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    fn create_instance(&self, first: bool) -> Result<Handle, IpcError> {
        let (descriptor, _sddl) = create_security_descriptor(&self.sid)?;
        let attributes = SecurityAttributes {
            n_length: std::mem::size_of::<SecurityAttributes>() as u32,
            lp_security_descriptor: descriptor,
            b_inherit_handle: 0,
        };
        let open_mode = PIPE_ACCESS_DUPLEX
            | FILE_FLAG_OVERLAPPED
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        let pipe_mode =
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let max_instances = self.limits.max_connections.min(i32::MAX as usize) as u32;
        let handle = unsafe {
            CreateNamedPipeW(
                self.pipe_name_wide.as_ptr(),
                open_mode,
                pipe_mode,
                max_instances,
                PIPE_BUFFER_BYTES,
                PIPE_BUFFER_BYTES,
                0,
                &attributes,
            )
        };
        let error = if handle == INVALID_HANDLE_VALUE {
            Some(io::Error::last_os_error())
        } else {
            None
        };
        unsafe {
            LocalFree(descriptor.cast::<c_void>());
        }
        match error {
            Some(error) => Err(IpcError::Pipe(format!(
                "CreateNamedPipeW({}): {error}",
                self.pipe_name
            ))),
            None => Ok(handle),
        }
    }

    /// Creates a new listen instance (or reuses the one created by [`bind`]).
    fn next_instance(&self) -> Result<Handle, IpcError> {
        let existing = self
            .first_instance
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        match existing {
            Some(handle) => Ok(handle),
            None => self.create_instance(false),
        }
    }

    /// Waits for one client to connect to a new listen instance.
    ///
    /// Returns `Ok(None)` when [`Self::stop`] was signaled before a client
    /// connected. The returned stream is ready for reads and writes; the
    /// caller is responsible for peer verification (see [`server_peer`]).
    pub fn accept(&self) -> Result<Option<PipeStream>, IpcError> {
        let handle = self.next_instance()?;
        let io_event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if io_event.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                CloseHandle(handle);
            }
            return Err(io_error("CreateEventW(connect)", error));
        }
        let mut overlapped = Overlapped {
            h_event: io_event,
            ..Overlapped::default()
        };
        let ok = unsafe { ConnectNamedPipe(handle, &mut overlapped) };
        let mut connected = ok != 0;
        if !connected {
            let code = last_error();
            if code == ERROR_IO_PENDING {
                let handles = [io_event, self.stop_event];
                let waited = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                if waited == WAIT_OBJECT_0 {
                    let mut transferred: u32 = 0;
                    let result =
                        unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 1) };
                    if result != 0 {
                        connected = true;
                    } else {
                        let error = io::Error::last_os_error();
                        unsafe {
                            CloseHandle(io_event);
                            CloseHandle(handle);
                        }
                        return Err(io_error("ConnectNamedPipe", error));
                    }
                } else if waited == WAIT_OBJECT_0_PLUS_ONE {
                    // Stop requested: cancel the pending connect and reap it.
                    let mut transferred: u32 = 0;
                    unsafe {
                        CancelIoEx(handle, &overlapped);
                        GetOverlappedResult(handle, &overlapped, &mut transferred, 1);
                        CloseHandle(io_event);
                        CloseHandle(handle);
                    }
                    return Ok(None);
                } else {
                    let error = io::Error::last_os_error();
                    unsafe {
                        CloseHandle(io_event);
                        CloseHandle(handle);
                    }
                    let detail = if waited == WAIT_FAILED {
                        format!("WaitForMultipleObjects failed: {error}")
                    } else {
                        format!("WaitForMultipleObjects returned {waited}")
                    };
                    return Err(IpcError::Pipe(detail));
                }
            } else if code == ERROR_PIPE_CONNECTED {
                connected = true;
            } else {
                let error = io::Error::from_raw_os_error(code as i32);
                unsafe {
                    CloseHandle(io_event);
                    CloseHandle(handle);
                }
                return Err(IpcError::Pipe(format!("ConnectNamedPipe: {error}")));
            }
        }
        unsafe {
            CloseHandle(io_event);
        }
        if !connected {
            unsafe {
                CloseHandle(handle);
            }
            return Ok(None);
        }
        let stream = PipeStream::from_handle(handle)?;
        Ok(Some(stream))
    }

    /// Wakes the accept loop: pending accepts return `Ok(None)`.
    pub fn stop(&self) {
        unsafe {
            SetEvent(self.stop_event);
        }
    }

    /// True after [`Self::stop`].
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        unsafe { WaitForSingleObject(self.stop_event, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for PipeListener {
    fn drop(&mut self) {
        self.stop();
        let pending = self
            .first_instance
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(handle) = pending {
            unsafe {
                CloseHandle(handle);
            }
        }
        unsafe {
            CloseHandle(self.stop_event);
        }
    }
}

/// Connects to a waiting pipe instance, retrying while the server is not yet
/// listening or all instances are busy, up to `timeout`.
pub fn connect_named_pipe(pipe_name: &str, timeout: Duration) -> Result<PipeStream, IpcError> {
    validate_pipe_name(pipe_name)?;
    let wide_name = wide(pipe_name);
    let deadline = Instant::now() + timeout;
    loop {
        let handle = unsafe {
            CreateFileW(
                wide_name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_NONE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            return PipeStream::from_handle(handle);
        }
        let code = last_error();
        let now = Instant::now();
        if now >= deadline {
            return Err(IpcError::ConnectTimeout {
                pipe_name: pipe_name.to_owned(),
                after_ms: timeout.as_millis().min(u128::from(u64::MAX)) as u64,
            });
        }
        let remaining = deadline - now;
        let remaining_ms = remaining.as_millis().min(120_000) as u32;
        match code {
            ERROR_PIPE_BUSY => {
                let waited = unsafe { WaitNamedPipeW(wide_name.as_ptr(), remaining_ms.max(1)) };
                if waited == 0 && last_error() == ERROR_SEM_TIMEOUT {
                    // One server instance may free up later; keep trying until the deadline.
                }
            }
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => {
                std::thread::sleep(remaining.min(Duration::from_millis(15)));
            }
            ERROR_ACCESS_DENIED => {
                return Err(IpcError::Pipe(format!(
                    "CreateFileW({pipe_name}): access denied"
                )));
            }
            other => {
                let error = io::Error::from_raw_os_error(other as i32);
                return Err(IpcError::Pipe(format!("CreateFileW({pipe_name}): {error}")));
            }
        }
    }
}

/// Builds a `PipeListener` for the given limits using the default pipe name,
/// mostly useful for tests and server startup.
pub fn bind_default(limits: IpcLimits) -> Result<PipeListener, IpcError> {
    let name = default_pipe_name()?;
    PipeListener::bind(&name, limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_name_validation() {
        assert!(validate_pipe_name(r"\\.\pipe\DroidExtend.Engine.S-1-5-21-1-2-3-1000").is_ok());
        assert!(matches!(
            validate_pipe_name(r"C:\temp\pipe"),
            Err(IpcError::InvalidConfig(_))
        ));
        assert!(matches!(
            validate_pipe_name(r"\\.\pipe\"),
            Err(IpcError::InvalidConfig(_))
        ));
        assert!(matches!(
            validate_pipe_name(r"\\.\pipe\a\b"),
            Err(IpcError::InvalidConfig(_))
        ));
        assert!(validate_pipe_name(&format!(r"\\.\pipe\{}", "a".repeat(250))).is_err());
        assert!(validate_instance_suffix("preview-2_x").is_ok());
        assert!(validate_instance_suffix("bad suffix").is_err());
        assert!(validate_instance_suffix("bad\\suffix").is_err());
        assert!(validate_instance_suffix(&"a".repeat(33)).is_err());
    }

    #[test]
    fn current_user_sid_looks_like_a_sid() {
        let sid = current_user_sid().expect("token user SID");
        assert!(sid.starts_with("S-1-"), "unexpected SID: {sid}");
    }

    #[test]
    fn default_pipe_name_uses_prefix_and_sid() {
        let name = default_pipe_name().expect("default pipe name");
        assert!(
            name.starts_with(r"\\.\pipe\DroidExtend.Engine.S-1-"),
            "{name}"
        );
    }
}
