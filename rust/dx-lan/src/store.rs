//! Persistent pairing store (`wireless.json`).
//!
//! The store keeps the PC identifier and every paired phone (including its
//! 32-byte pairing token). Writes go to a uniquely named temporary file in
//! the same directory and are renamed over the target, so a crash can never
//! leave a half-written `wireless.json` behind. A missing or corrupt file is
//! treated as an empty store.
//!
//! Tokens are secrets: [`PairedDevice`]'s `Debug` implementation redacts
//! them and this module never logs a token. On disk the token is sealed with
//! Windows DPAPI in the current user's scope (see [`crate::dpapi`]); only the
//! opaque `dpapi:v1:<hex>` blob is written. `wireless.json` files from older
//! versions still load (plain hex or a byte array); the next write turns
//! their tokens into protected blobs. A protection failure is reported as an
//! error and never falls back to plaintext.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use dx_core::crypto::{hex_decode, hex_encode};
use dx_core::paths::PathResolver;
use dx_core::serde_json::{self, Map, Value};

use crate::dpapi;
use crate::service::{DEFAULT_HOST_PORT, DEFAULT_TOUCH_PORT};

/// File name of the pairing store inside the user data directory.
pub const WIRELESS_FILE_NAME: &str = "wireless.json";

/// Length of a stored pairing token in bytes.
pub const TOKEN_BYTES: usize = 32;

/// Monotonic suffix that keeps temporary file names unique per process.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// One paired phone as persisted in `wireless.json`.
///
/// The `token` is the raw 32-byte shared secret (stored as lowercase hex in
/// the file). `Debug` prints the token length instead of its bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct PairedDevice {
    /// Phone `device_id` (32 lowercase hex characters).
    pub id: String,
    /// Display name last announced by the phone.
    pub name: String,
    /// Last known IPv4 address of the phone.
    pub ip: String,
    /// Last known UDP port of the phone (its LAN port).
    pub port: u16,
    /// PC video TCP port recorded when the phone was paired.
    pub host_port: u16,
    /// PC touch TCP port recorded when the phone was paired.
    pub touch_port: u16,
    /// Raw 32-byte pairing token (secret; never log it).
    pub token: Vec<u8>,
    /// Unix timestamp in seconds of the last successful pairing.
    pub paired_at: u64,
    /// Whether the user chose to trust this phone after pairing.
    ///
    /// Fresh pairings are saved as `false`; the UI asks the user and calls
    /// [`PairingStore::set_trusted`]. Records written before the trust prompt
    /// existed (no `trusted` field in `wireless.json`) load as `true`.
    pub trusted: bool,
}

impl fmt::Debug for PairedDevice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PairedDevice")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("ip", &self.ip)
            .field("port", &self.port)
            .field("host_port", &self.host_port)
            .field("touch_port", &self.touch_port)
            .field(
                "token",
                &format_args!("<redacted, {} bytes>", self.token.len()),
            )
            .field("paired_at", &self.paired_at)
            .field("trusted", &self.trusted)
            .finish()
    }
}

/// In-memory image of `wireless.json`.
#[derive(Debug, Clone, Default)]
struct StoreState {
    pc_id: Option<String>,
    devices: Vec<PairedDevice>,
}

/// Lock a mutex, recovering the guard if a previous holder panicked.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A cloneable handle to the pairing store.
///
/// Cloning shares the same in-memory state, so every clone observes the
/// same devices. All mutating methods persist the whole store atomically.
#[derive(Clone)]
pub struct PairingStore {
    path: PathBuf,
    state: Arc<Mutex<StoreState>>,
}

impl fmt::Debug for PairingStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = lock(&self.state);
        formatter
            .debug_struct("PairingStore")
            .field("path", &self.path)
            .field("pc_id", &state.pc_id)
            .field("devices", &state.devices.len())
            .finish()
    }
}

impl PairingStore {
    /// Default store location: `wireless.json` inside `dx-core`'s user data
    /// directory (`PathResolver::from_process().data_dir()`).
    #[must_use]
    pub fn default_path() -> PathBuf {
        PathResolver::from_process()
            .data_dir()
            .join(WIRELESS_FILE_NAME)
    }

    /// Open the store at the default location, falling back to an empty
    /// state if the file does not exist or is unreadable/corrupt.
    #[must_use]
    pub fn open_default() -> Self {
        Self::open(Self::default_path())
    }

    /// Open (or create lazily) the store at `path`.
    ///
    /// A missing, unreadable or corrupt file yields an empty store; the file
    /// is only touched on the next write. Entries that fail validation
    /// (for example a token that is not 32 bytes) are skipped individually so
    /// one bad record cannot discard the others.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let state = match fs::read(&path) {
            Ok(bytes) => {
                let (state, legacy_tokens) = parse_state(&bytes);
                if legacy_tokens {
                    // Older files hold the token as plain lowercase hex. Seal
                    // it with DPAPI right away instead of waiting for the next
                    // unrelated write. On failure the old file stays exactly
                    // as it was (never rewrite it with plaintext).
                    if let Err(error) = persist(&path, &state) {
                        eprintln!(
                            "dx-lan: could not protect the stored pairing tokens with DPAPI: {error}"
                        );
                    }
                }
                state
            }
            Err(_) => StoreState::default(),
        };
        Self {
            path,
            state: Arc::new(Mutex::new(state)),
        }
    }

    /// Path of the backing `wireless.json` file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Persisted PC identifier, if one has been generated yet.
    #[must_use]
    pub fn pc_id(&self) -> Option<String> {
        lock(&self.state).pc_id.clone()
    }

    /// Set and persist the PC identifier. Empty identifiers are rejected.
    ///
    /// # Errors
    ///
    /// Returns an error when `pc_id` is empty or the file cannot be written.
    pub fn set_pc_id(&self, pc_id: &str) -> io::Result<()> {
        let pc_id = pc_id.trim();
        if pc_id.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "pc_id must not be empty",
            ));
        }
        let mut state = lock(&self.state);
        state.pc_id = Some(pc_id.to_string());
        persist(&self.path, &state)
    }

    /// All paired devices in persisted order.
    #[must_use]
    pub fn devices(&self) -> Vec<PairedDevice> {
        lock(&self.state).devices.clone()
    }

    /// One paired device by id.
    #[must_use]
    pub fn get(&self, device_id: &str) -> Option<PairedDevice> {
        lock(&self.state)
            .devices
            .iter()
            .find(|device| device.id == device_id)
            .cloned()
    }

    /// The raw 32-byte token of a paired device, if it is paired.
    #[must_use]
    pub fn token_for(&self, device_id: &str) -> Option<Vec<u8>> {
        lock(&self.state)
            .devices
            .iter()
            .find(|device| device.id == device_id)
            .map(|device| device.token.clone())
    }

    /// Insert a device or replace the existing record with the same id, then
    /// persist the store.
    ///
    /// A record with an empty id or a token that is not 32 bytes long is
    /// rejected with `InvalidInput`.
    ///
    /// # Errors
    ///
    /// Returns an error when the record is invalid or the file cannot be
    /// written (the in-memory state is updated even if persisting fails, and
    /// the next successful write stores it).
    pub fn upsert(&self, device: PairedDevice) -> io::Result<()> {
        if device.id.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "device id must not be empty",
            ));
        }
        if device.token.len() != TOKEN_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "pairing token must be exactly 32 bytes",
            ));
        }
        let mut state = lock(&self.state);
        if let Some(existing) = state
            .devices
            .iter_mut()
            .find(|existing| existing.id == device.id)
        {
            *existing = device;
        } else {
            state.devices.push(device);
        }
        persist(&self.path, &state)
    }

    /// Remove a device by id and persist the store.
    ///
    /// Returns `Ok(true)` when a record was removed and `Ok(false)` when the
    /// id was not paired (nothing is written in that case).
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be written; the record is still
    /// removed from memory.
    pub fn remove(&self, device_id: &str) -> io::Result<bool> {
        let mut state = lock(&self.state);
        let before = state.devices.len();
        state.devices.retain(|device| device.id != device_id);
        if state.devices.len() == before {
            return Ok(false);
        }
        persist(&self.path, &state)?;
        Ok(true)
    }

    /// Change the `trusted` flag of a paired device and persist the store.
    ///
    /// Returns `Ok(true)` when a record with `device_id` exists and
    /// `Ok(false)` when it does not (nothing is written then). The flag is
    /// only written when it actually changes. When persisting fails the
    /// in-memory flag is still updated and the next successful write stores
    /// it, matching [`PairingStore::upsert`].
    ///
    /// # Errors
    ///
    /// Returns an error when the updated store cannot be written.
    pub fn set_trusted(&self, device_id: &str, trusted: bool) -> io::Result<bool> {
        let mut state = lock(&self.state);
        let Some(device) = state
            .devices
            .iter_mut()
            .find(|device| device.id == device_id)
        else {
            return Ok(false);
        };
        if device.trusted != trusted {
            device.trusted = trusted;
            persist(&self.path, &state)?;
        }
        Ok(true)
    }

    /// Persist the current in-memory state atomically.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory or the target file cannot be
    /// written.
    pub fn save(&self) -> io::Result<()> {
        let state = lock(&self.state);
        persist(&self.path, &state)
    }

    /// Record the latest name/ip/port announced by a paired phone; writes the
    /// file only when something actually changed. Returns whether it changed.
    pub(crate) fn refresh_endpoint(
        &self,
        device_id: &str,
        name: &str,
        ip: &str,
        port: u16,
    ) -> io::Result<bool> {
        let mut state = lock(&self.state);
        let Some(device) = state
            .devices
            .iter_mut()
            .find(|device| device.id == device_id)
        else {
            return Ok(false);
        };
        let mut changed = false;
        let new_name = if name.is_empty() {
            device.name.clone()
        } else {
            name.to_string()
        };
        if device.name != new_name {
            device.name = new_name;
            changed = true;
        }
        if device.ip != ip {
            device.ip = ip.to_string();
            changed = true;
        }
        if device.port != port {
            device.port = port;
            changed = true;
        }
        if !changed {
            return Ok(false);
        }
        persist(&self.path, &state)?;
        Ok(true)
    }

    /// Update the recorded video/touch ports of every paired device and
    /// persist when anything changed. Returns whether the file was written.
    pub(crate) fn update_ports(&self, host_port: u16, touch_port: u16) -> io::Result<bool> {
        let mut state = lock(&self.state);
        let mut changed = false;
        for device in &mut state.devices {
            if device.host_port != host_port {
                device.host_port = host_port;
                changed = true;
            }
            if device.touch_port != touch_port {
                device.touch_port = touch_port;
                changed = true;
            }
        }
        if !changed {
            return Ok(false);
        }
        persist(&self.path, &state)?;
        Ok(true)
    }
}

/// Current wall-clock time in Unix seconds (0 if the clock is before 1970).
pub(crate) fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|delta| delta.as_secs())
        .unwrap_or(0)
}

/// Serialize the state into the `wireless.json` document.
///
/// Every token is sealed with DPAPI first; a failure to protect is returned
/// as an error so the caller never writes a plain token.
fn state_to_json(state: &StoreState) -> io::Result<Value> {
    let mut devices: Vec<Value> = Vec::with_capacity(state.devices.len());
    for device in &state.devices {
        let sealed = dpapi::protect(&device.token)?;
        let token_text = format!("{}{}", dpapi::TOKEN_PREFIX, hex_encode(&sealed));
        devices.push(serde_json::json!({
            "id": device.id,
            "name": device.name,
            "ip": device.ip,
            "last_ip": device.ip,
            "port": device.port,
            "host_port": device.host_port,
            "touch_port": device.touch_port,
            "token": token_text,
            "paired_at": device.paired_at,
            "trusted": device.trusted,
        }));
    }
    Ok(serde_json::json!({
        "pc_id": state.pc_id.clone().unwrap_or_default(),
        "devices": devices,
    }))
}

/// Read an integer field that must fit a `u16`.
fn u16_field(object: &Map<String, Value>, key: &str) -> Option<u16> {
    u16::try_from(object.get(key)?.as_u64()?).ok()
}

/// Decode a token read from `wireless.json`.
///
/// Accepts the DPAPI-protected form (`dpapi:v1:<hex>`), legacy lowercase hex
/// text and a JSON byte array. The boolean is `true` for a protected token
/// and `false` for the two legacy plaintext encodings (which the store then
/// re-writes protected).
fn parse_token(value: &Value) -> Option<(Vec<u8>, bool)> {
    let bytes = match value {
        Value::String(text) => {
            let text = text.trim();
            if let Some(encoded) = text.strip_prefix(dpapi::TOKEN_PREFIX) {
                let Some(blob) = hex_decode(encoded) else {
                    eprintln!("dx-lan: a stored pairing token has an invalid dpapi blob");
                    return None;
                };
                match dpapi::unprotect(&blob) {
                    Ok(plain) if plain.len() == TOKEN_BYTES => return Some((plain, true)),
                    Ok(_) => {
                        eprintln!(
                            "dx-lan: a stored pairing token decrypted to an unexpected length"
                        );
                        return None;
                    }
                    Err(error) => {
                        eprintln!(
                            "dx-lan: could not decrypt a stored pairing token with DPAPI ({error}); that device must pair again"
                        );
                        return None;
                    }
                }
            }
            hex_decode(text)?
        }
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let byte = u8::try_from(item.as_u64()?).ok()?;
                out.push(byte);
            }
            out
        }
        _ => return None,
    };
    (bytes.len() == TOKEN_BYTES).then_some((bytes, false))
}

/// Parse a `wireless.json` document; anything unreadable yields an empty state.
///
/// The boolean reports whether any record still carried a legacy plaintext
/// token, which asks the caller to re-save the document protected.
fn parse_state(bytes: &[u8]) -> (StoreState, bool) {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return (StoreState::default(), false);
    };
    let Some(root) = value.as_object() else {
        return (StoreState::default(), false);
    };
    let mut legacy_tokens = false;
    let pc_id = root
        .get("pc_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);
    let mut devices: Vec<PairedDevice> = Vec::new();
    if let Some(items) = root.get("devices").and_then(Value::as_array) {
        for item in items {
            let Some(object) = item.as_object() else {
                continue;
            };
            let Some(id) = object
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
            else {
                continue;
            };
            let Some((token, protected)) = object.get("token").and_then(parse_token) else {
                continue;
            };
            legacy_tokens |= !protected;
            let name = object
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let ip = object
                .get("ip")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .or_else(|| {
                    object
                        .get("last_ip")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                })
                .unwrap_or_default()
                .to_string();
            let port = u16_field(object, "port").unwrap_or(0);
            let host_port = u16_field(object, "host_port").unwrap_or(DEFAULT_HOST_PORT);
            let touch_port = u16_field(object, "touch_port").unwrap_or(DEFAULT_TOUCH_PORT);
            let paired_at = object.get("paired_at").and_then(Value::as_u64).unwrap_or(0);
            // Older `wireless.json` files predate the trust prompt and have no
            // `trusted` field; those records stay trusted.
            let trusted = object
                .get("trusted")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let device = PairedDevice {
                id,
                name,
                ip,
                port,
                host_port,
                touch_port,
                token,
                paired_at,
                trusted,
            };
            if let Some(existing) = devices.iter_mut().find(|existing| existing.id == device.id) {
                *existing = device;
            } else {
                devices.push(device);
            }
        }
    }
    (StoreState { pc_id, devices }, legacy_tokens)
}

/// Write `state` to `path` atomically: unique temporary file in the same
/// directory, flushed to disk, then renamed over the target.
fn persist(path: &Path, state: &StoreState) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let document = state_to_json(state)?;
    let mut bytes = serde_json::to_vec_pretty(&document)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    bytes.push(b'\n');

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "store path has no file name")
        })?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|delta| delta.as_millis())
        .unwrap_or(0);
    let pid = std::process::id();

    let mut last_error: Option<io::Error> = None;
    for _ in 0..16 {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_name = format!(".{file_name}.{pid}.{millis}.{sequence}.tmp");
        let temp_path = match parent {
            Some(parent) => parent.join(&temp_name),
            None => PathBuf::from(&temp_name),
        };
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                last_error = Some(error);
                continue;
            }
            Err(error) => return Err(error),
        };
        let write_result = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }
        if let Err(error) = fs::rename(&temp_path, path) {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }
        return Ok(());
    }
    Err(last_error.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no unique temporary file name",
        )
    }))
}
