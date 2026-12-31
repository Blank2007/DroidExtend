//! Windows DPAPI protection for the pairing tokens stored in `wireless.json`.
//!
//! `wireless.json` holds every paired phone's 32-byte pairing token. Older
//! versions wrote that token as plain lowercase hex, so any process running as
//! the same user — or a copy of the file — could read it. From protocol v2
//! on the token is sealed with Windows DPAPI in the current user's scope
//! (`CryptProtectData` / `CryptUnprotectData`) and only the opaque blob is
//! persisted, as lowercase hex behind the [`TOKEN_PREFIX`] marker.
//!
//! The blob is bound to the Windows user account that created it: copying
//! `wireless.json` to another account or computer makes the token
//! undecryptable. Such a record is skipped on load (the phone has to pair
//! again); the store never falls back to writing a plain token.
//!
//! Records written by older versions still load — `store.rs` turns their
//! plain hex into a protected token the next time the file is written.

use std::io;

/// Marker in front of the lowercase-hex DPAPI blob in `wireless.json`.
pub const TOKEN_PREFIX: &str = "dpapi:v1:";

/// Encrypts `plain` for the current Windows user.
///
/// The returned bytes are the opaque DPAPI blob (a few hundred bytes with
/// the default protection); `plain` is left untouched.
///
/// # Errors
///
/// Returns the last OS error reported by `CryptProtectData`. On systems
/// without DPAPI this is an `Unsupported` error.
pub(crate) fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
    platform::protect(plain)
}

/// Decrypts a blob previously returned by [`protect`] for the same user.
///
/// # Errors
///
/// Returns the last OS error reported by `CryptUnprotectData` (for example
/// when the blob was tampered with, or comes from another user or machine).
pub(crate) fn unprotect(blob: &[u8]) -> io::Result<Vec<u8>> {
    platform::unprotect(blob)
}

#[cfg(windows)]
mod platform {
    #![allow(unsafe_code)]

    use std::io;
    use std::os::raw::c_void;
    use std::ptr;

    /// Do not show a UI prompt (DPAPI never needs one here, but be explicit).
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    /// `DATA_BLOB` from `wincrypt.h`.
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    // The two DPAPI entry points live in crypt32.dll and are exported without
    // a W suffix; LocalFree (kernel32) releases the output buffer they
    // allocate.
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    /// Runs one DPAPI call and copies the output blob out of the buffer that
    /// the OS allocated for us (wiped and freed with `LocalFree`).
    fn call(input: &[u8], encrypting: bool) -> io::Result<Vec<u8>> {
        if input.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "DPAPI input is empty",
            ));
        }
        let length = u32::try_from(input.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "DPAPI input is too large"))?;
        let in_blob = DataBlob {
            cb_data: length,
            pb_data: input.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: both `DATA_BLOB`s are valid for the duration of the call;
        // the output buffer is owned by the OS until `LocalFree` below.
        let ok = unsafe {
            if encrypting {
                CryptProtectData(
                    &in_blob,
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out_blob,
                )
            } else {
                CryptUnprotectData(
                    &in_blob,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out_blob,
                )
            }
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut result = Vec::new();
        if !out_blob.pb_data.is_null() && out_blob.cb_data > 0 {
            // SAFETY: DPAPI reported success and filled `cb_data` bytes.
            let bytes =
                unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
            result.extend_from_slice(bytes);
            // Wipe the plaintext scratch copy before handing it back.
            // SAFETY: the same buffer, still owned by us until LocalFree.
            unsafe {
                ptr::write_bytes(out_blob.pb_data, 0, out_blob.cb_data as usize);
            }
        }
        if !out_blob.pb_data.is_null() {
            // SAFETY: the pointer was allocated by DPAPI with LocalAlloc.
            unsafe {
                LocalFree(out_blob.pb_data.cast());
            }
        }
        Ok(result)
    }

    pub(super) fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
        call(plain, true)
    }

    pub(super) fn unprotect(blob: &[u8]) -> io::Result<Vec<u8>> {
        call(blob, false)
    }
}

#[cfg(not(windows))]
mod platform {
    use std::io;

    pub(super) fn protect(_plain: &[u8]) -> io::Result<Vec<u8>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "DPAPI token protection is only available on Windows",
        ))
    }

    pub(super) fn unprotect(_blob: &[u8]) -> io::Result<Vec<u8>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "DPAPI token protection is only available on Windows",
        ))
    }
}
