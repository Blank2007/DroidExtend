//! OS-backed randomness for session keys, handshake nonces and identifiers.
//!
//! Windows uses `BCryptGenRandom` with the system-preferred RNG; Unix-like
//! systems read `/dev/urandom`. Both paths return `false` instead of panicking
//! when the OS source is unavailable, so callers can refuse the operation.

#[cfg(windows)]
mod os {
    #![allow(unsafe_code)]

    use std::ffi::c_void;

    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;

    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(algorithm: *mut c_void, buffer: *mut u8, length: u32, flags: u32)
            -> i32;
    }

    pub(super) fn fill(buf: &mut [u8]) -> bool {
        if buf.is_empty() {
            return true;
        }
        let Ok(length) = u32::try_from(buf.len()) else {
            return false;
        };
        // SAFETY: `buf` is a valid writable slice of exactly `length` bytes
        // for the duration of the call; a null algorithm handle together with
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG is the documented way to ask for
        // the system-preferred RNG.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                length,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        status == 0
    }
}

#[cfg(unix)]
mod os {
    use std::fs::File;
    use std::io::Read;

    pub(super) fn fill(buf: &mut [u8]) -> bool {
        if buf.is_empty() {
            return true;
        }
        match File::open("/dev/urandom") {
            Ok(mut file) => file.read_exact(buf).is_ok(),
            Err(_) => false,
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod os {
    pub(super) fn fill(_buf: &mut [u8]) -> bool {
        false
    }
}

/// Fill `buf` with bytes from the operating system's random source.
///
/// Returns `false` (leaving the buffer in an unspecified state) when the
/// source cannot be used; callers must not fall back to predictable values
/// for secrets.
pub fn fill_bytes(buf: &mut [u8]) -> bool {
    os::fill(buf)
}

/// Return `len` fresh random bytes, or `None` when the OS source fails.
#[must_use]
pub fn random_bytes(len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; len];
    if fill_bytes(&mut out) {
        Some(out)
    } else {
        None
    }
}

/// Return a fresh random 32-byte array, or `None` when the OS source fails.
#[must_use]
pub fn random_array32() -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    if fill_bytes(&mut out) {
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_bytes_vary_and_are_not_zero() {
        let first = random_bytes(32).expect("OS randomness available");
        let second = random_bytes(32).expect("OS randomness available");
        assert_ne!(first, second);
        assert_ne!(first, vec![0u8; 32]);
        assert!(fill_bytes(&mut []));
        let array = random_array32().expect("OS randomness available");
        assert_ne!(array, [0u8; 32]);
    }
}
