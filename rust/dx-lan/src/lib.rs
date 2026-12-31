//! `dx-lan`: wireless LAN discovery, six-digit-code pairing, the pairing
//! store and token proofs for the `lan1` UDP protocol.
//!
//! The phone broadcasts `announce` datagrams; [`LanService`] answers each one
//! with an `ack`, keeps the nearby-device table online for five seconds after
//! the last announce and exposes paired (even offline) plus nearby unpaired
//! devices through [`LanService::devices`]. Pairing is initiated by the PC:
//! [`LanService::begin_pairing`] sends `pair_begin` to the phone and waits for
//! `pair_begin_ok` (the phone's nonce and a ttl); the phone then shows a
//! six-digit code and [`LanService::pair`] completes the SPAKE-like exchange
//! described in [`protocol`]: the session key is derived from the code and
//! both nonces, the phone proves knowledge of the code, and the PC seals a
//! fresh 32-byte token with a keystream derived from the same key. A newly
//! paired record is saved with `trusted: false` until the user confirms via
//! [`LanService::set_trusted`]. Tokens live in [`PairingStore`]
//! (`wireless.json`).
//!
//! Everything is plain `std`: one background thread per service, a UDP socket
//! with a read timeout, and `Mutex`/`Condvar` for coordination. No `unsafe`
//! code and no third-party crates are used. Pairing codes and tokens are never
//! logged.
//!
//! ```no_run
//! use dx_lan::{LanConfig, LanService, PairingStore};
//!
//! let store = PairingStore::open_default();
//! let service = LanService::start(LanConfig::new(), store)?;
//! for device in service.devices() {
//!     println!(
//!         "{} {} online={} paired={} trusted={}",
//!         device.id, device.name, device.online, device.paired, device.trusted
//!     );
//! }
//! let _ = service.set_trusted("phone-id", true);
//! service.stop();
//! # Ok::<(), std::io::Error>(())
//! ```

#![deny(missing_docs)]

mod dpapi;
pub mod protocol;
mod random;
mod service;
mod store;

#[cfg(test)]
mod tests;

pub use dpapi::TOKEN_PREFIX as PROTECTED_TOKEN_PREFIX;
pub use service::{
    LanConfig, LanDevice, LanService, PairError, DEFAULT_DISCOVERY_PORT, DEFAULT_HOST_PORT,
    DEFAULT_TOUCH_PORT, DEVICE_TTL, PAIR_MAX_SENDS, PAIR_RESEND_INTERVAL, PAIR_SESSION_TTL,
    PAIR_SESSION_TTL_MAX_SECS, PAIR_SESSION_TTL_MIN_SECS, PAIR_TIMEOUT, RECV_TIMEOUT,
};
pub use store::{PairedDevice, PairingStore, TOKEN_BYTES, WIRELESS_FILE_NAME};
