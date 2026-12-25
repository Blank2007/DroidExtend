//! Pure-std randomness for nonces, tokens and the PC identifier.
//!
//! `dx-lan` must not pull in a third-party crate and must not use `unsafe`,
//! so OS entropy is harvested through the standard library's
//! [`RandomState`] (each fresh instance is keyed by the OS CSPRNG) and mixed
//! with the wall clock, the process id, a process-wide counter and a stack
//! address. The resulting key feeds an HMAC-SHA256 counter-mode generator.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dx_core::crypto::{hex_encode, hmac_sha256, sha256};

/// Monotonic per-process counter mixed into every seed.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Build a fresh 32-byte seed from std's OS-seeded hashers and process state.
fn seed() -> [u8; 32] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|delta| delta.as_nanos())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let local = 0u8;
    let stack_address = (&local as *const u8) as usize as u64;
    let mut material = Vec::with_capacity(256);
    material.extend_from_slice(&nanos.to_le_bytes());
    material.extend_from_slice(&sequence.to_le_bytes());
    material.extend_from_slice(&u64::from(std::process::id()).to_le_bytes());
    material.extend_from_slice(&stack_address.to_le_bytes());
    for round in 0..8u64 {
        let state = RandomState::new();
        let mut hasher = state.build_hasher();
        hasher.write_u64(round);
        hasher.write_u128(nanos);
        let first = hasher.finish();
        let mut hasher = state.build_hasher();
        hasher.write_u64(first ^ sequence);
        hasher.write_u64(stack_address.rotate_left(17));
        material.extend_from_slice(&first.to_le_bytes());
        material.extend_from_slice(&hasher.finish().to_le_bytes());
    }
    sha256(&material)
}

/// Fill `out` with random bytes from an HMAC-SHA256 counter-mode generator.
pub(crate) fn fill_random(out: &mut [u8]) {
    let key = seed();
    let mut offset = 0usize;
    let mut counter = 0u64;
    while offset < out.len() {
        let mut message = [0u8; 16];
        message[..8].copy_from_slice(b"dx-lan1 ");
        message[8..].copy_from_slice(&counter.to_be_bytes());
        let block = hmac_sha256(&key, &message);
        let take = (out.len() - offset).min(block.len());
        out[offset..offset + take].copy_from_slice(&block[..take]);
        offset += take;
        counter = counter.wrapping_add(1);
    }
}

/// Return `N` random bytes.
pub(crate) fn random_array<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    fill_random(&mut out);
    out
}

/// Return `bytes` random bytes encoded as lowercase hex.
pub(crate) fn random_hex(bytes: usize) -> String {
    let mut out = vec![0u8; bytes];
    fill_random(&mut out);
    hex_encode(&out)
}
