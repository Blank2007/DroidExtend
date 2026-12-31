//! v2 wireless transport security: a token-authenticated ChaCha20 stream.
//!
//! The full wire description lives in `docs/WIRELESS_SECURITY.md`. In short,
//! on the wireless video port the phone opens with `DXH2 <hz>`, `DXA2 <cn>`
//! and, after the PC's `DXC2 <sn>` challenge, `DXP2 <proof>`. The proof is
//! `HMAC-SHA256(token, "DXv2 client proof" || cn || sn)`. From then on each
//! direction is ChaCha20-encrypted with its own key and nonce derived from
//! the token and both random values.
//!
//! This module owns the line formats and the key schedule so the Rust server
//! (and tests) do not re-spell the labels. The Android client has a
//! byte-identical implementation in `SecureStream.java`.

use dx_core::crypto::{constant_time_eq, derive_key, hex_encode, hmac_sha256, ChaCha20};

/// First client line of a secured video handshake (`DXH2 <hz>`).
pub const HELLO_V2_MAGIC: &str = "DXH2";
/// Second client line: 16-byte client nonce (`DXA2 <32 lowercase hex>`).
pub const CLIENT_NONCE_MAGIC: &str = "DXA2";
/// Server challenge line: 16-byte server nonce (`DXC2 <32 lowercase hex>`).
pub const SERVER_NONCE_MAGIC: &str = "DXC2";
/// Third client line: the 32-byte proof (`DXP2 <64 lowercase hex>`).
pub const PROOF_MAGIC: &str = "DXP2";
/// Random values exchanged by both sides.
pub const NONCE_LEN: usize = 16;
/// Length of the HMAC-SHA256 proof.
pub const PROOF_LEN: usize = 32;
/// Maximum length of one handshake line including its LF.
pub const HANDSHAKE_LINE_MAX: usize = 128;
/// Length of the ChaCha20 nonce taken from each derived value.
pub const CIPHER_NONCE_LEN: usize = 12;

const LABEL_C2S_KEY: &[u8] = b"DXv2 c2s key";
const LABEL_S2C_KEY: &[u8] = b"DXv2 s2c key";
const LABEL_C2S_NONCE: &[u8] = b"DXv2 c2s nonce";
const LABEL_S2C_NONCE: &[u8] = b"DXv2 s2c nonce";
const LABEL_PROOF: &[u8] = b"DXv2 client proof";

/// Both direction ciphers of one secured session. Not `Debug` on purpose:
/// the ChaCha20 states must not be printed.
pub struct SessionCipher {
    outgoing: ChaCha20,
    incoming: ChaCha20,
}

impl SessionCipher {
    /// Encrypts one chunk of the PC→phone direction (in place).
    pub fn apply_outgoing(&mut self, data: &mut [u8]) {
        self.outgoing.apply(data);
    }

    /// Decrypts one chunk of the phone→PC direction (in place).
    pub fn apply_incoming(&mut self, data: &mut [u8]) {
        self.incoming.apply(data);
    }
}

fn context(client_nonce: &[u8; NONCE_LEN], server_nonce: &[u8; NONCE_LEN]) -> [u8; NONCE_LEN * 2] {
    let mut out = [0u8; NONCE_LEN * 2];
    out[..NONCE_LEN].copy_from_slice(client_nonce);
    out[NONCE_LEN..].copy_from_slice(server_nonce);
    out
}

fn cipher_nonce(token: &[u8], label: &[u8], context: &[u8]) -> [u8; CIPHER_NONCE_LEN] {
    let derived = derive_key(token, label, context);
    let mut nonce = [0u8; CIPHER_NONCE_LEN];
    nonce.copy_from_slice(&derived[..CIPHER_NONCE_LEN]);
    nonce
}

/// The `DXP2` proof the phone sends after receiving the server nonce.
#[must_use]
pub fn client_proof(
    token: &[u8],
    client_nonce: &[u8; NONCE_LEN],
    server_nonce: &[u8; NONCE_LEN],
) -> [u8; PROOF_LEN] {
    hmac_sha256(token, &{
        let mut message = Vec::with_capacity(LABEL_PROOF.len() + NONCE_LEN * 2);
        message.extend_from_slice(LABEL_PROOF);
        message.extend_from_slice(client_nonce);
        message.extend_from_slice(server_nonce);
        message
    })
}

/// Constant-time check of a client proof.
#[must_use]
pub fn verify_client_proof(
    token: &[u8],
    client_nonce: &[u8; NONCE_LEN],
    server_nonce: &[u8; NONCE_LEN],
    proof: &[u8],
) -> bool {
    let expected = client_proof(token, client_nonce, server_nonce);
    constant_time_eq(&expected, proof)
}

/// Derives both direction ciphers from the token and the two random values.
#[must_use]
pub fn session_cipher(
    token: &[u8],
    client_nonce: &[u8; NONCE_LEN],
    server_nonce: &[u8; NONCE_LEN],
) -> SessionCipher {
    let context = context(client_nonce, server_nonce);
    let c2s_key = derive_key(token, LABEL_C2S_KEY, &context);
    let s2c_key = derive_key(token, LABEL_S2C_KEY, &context);
    let c2s_nonce = cipher_nonce(token, LABEL_C2S_NONCE, &context);
    let s2c_nonce = cipher_nonce(token, LABEL_S2C_NONCE, &context);
    SessionCipher {
        outgoing: ChaCha20::with_nonce(s2c_key, s2c_nonce),
        incoming: ChaCha20::with_nonce(c2s_key, c2s_nonce),
    }
}

/// Strict lowercase hexadecimal decoding (uppercase is rejected).
fn decode_lower_hex_exact(text: &[u8], bytes: usize) -> Option<Vec<u8>> {
    if text.len() != bytes * 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    for pair in text.chunks_exact(2) {
        let nibble = |byte: u8| -> Option<u8> {
            match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                _ => None,
            }
        };
        out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
    }
    Some(out)
}

fn fixed_array<const N: usize>(bytes: Vec<u8>) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes);
    out
}

fn line_with_hex(magic: &str, bytes: &[u8]) -> String {
    format!("{magic} {}\n", hex_encode(bytes))
}

fn parse_line<'a>(line: &'a str, magic: &str) -> Option<&'a str> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let rest = line.strip_prefix(magic)?;
    rest.strip_prefix(' ')
}

/// `DXA2 <cn 32 lowercase hex>\n`.
#[must_use]
pub fn client_nonce_line(client_nonce: &[u8; NONCE_LEN]) -> String {
    line_with_hex(CLIENT_NONCE_MAGIC, client_nonce)
}

/// `DXC2 <sn 32 lowercase hex>\n`.
#[must_use]
pub fn server_nonce_line(server_nonce: &[u8; NONCE_LEN]) -> String {
    line_with_hex(SERVER_NONCE_MAGIC, server_nonce)
}

/// `DXP2 <proof 64 lowercase hex>\n`.
#[must_use]
pub fn proof_line(proof: &[u8; PROOF_LEN]) -> String {
    line_with_hex(PROOF_MAGIC, proof)
}

/// Parses a `DXA2` line (LF optional, trailing CR tolerated) into a nonce.
#[must_use]
pub fn parse_client_nonce_line(line: &str) -> Option<[u8; NONCE_LEN]> {
    let hex = parse_line(line, CLIENT_NONCE_MAGIC)?;
    decode_lower_hex_exact(hex.as_bytes(), NONCE_LEN).map(fixed_array)
}

/// Parses a `DXC2` line into the server nonce.
#[must_use]
pub fn parse_server_nonce_line(line: &str) -> Option<[u8; NONCE_LEN]> {
    let hex = parse_line(line, SERVER_NONCE_MAGIC)?;
    decode_lower_hex_exact(hex.as_bytes(), NONCE_LEN).map(fixed_array)
}

/// Parses a `DXP2` line into the 32-byte proof.
#[must_use]
pub fn parse_proof_line(line: &str) -> Option<[u8; PROOF_LEN]> {
    let hex = parse_line(line, PROOF_MAGIC)?;
    decode_lower_hex_exact(hex.as_bytes(), PROOF_LEN).map(fixed_array)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: [u8; 32] = [7u8; 32];

    #[test]
    fn lines_round_trip_and_reject_uppercase_or_wrong_length() {
        let nonce = [0xab_u8; 16];
        let line = client_nonce_line(&nonce);
        assert_eq!(line, format!("DXA2 {}\n", "ab".repeat(16)));
        assert_eq!(parse_client_nonce_line(&line), Some(nonce));
        assert_eq!(parse_client_nonce_line(line.trim_end()), Some(nonce));
        assert_eq!(
            parse_client_nonce_line(&format!("DXA2 {}\r\n", "ab".repeat(16))),
            Some(nonce)
        );
        assert_eq!(
            parse_client_nonce_line(&format!("DXA2 {}\n", "AB".repeat(16))),
            None
        );
        assert_eq!(
            parse_client_nonce_line(&format!("DXA2 {}\n", "ab".repeat(15))),
            None
        );
        assert_eq!(
            parse_client_nonce_line(&format!("DXA1 {}\n", "ab".repeat(16))),
            None
        );
        let server = server_nonce_line(&nonce);
        assert!(server.starts_with("DXC2 "));
        assert_eq!(parse_server_nonce_line(&server), Some(nonce));
        assert_eq!(parse_server_nonce_line(&client_nonce_line(&nonce)), None);
        let proof = [0x5a_u8; PROOF_LEN];
        let line = proof_line(&proof);
        assert_eq!(parse_proof_line(&line), Some(proof));
        assert_eq!(
            parse_proof_line(&format!("DXP2 {}\n", "5a".repeat(31))),
            None
        );
    }

    #[test]
    fn proof_is_bound_to_token_and_both_nonces() {
        let cn = [1u8; 16];
        let sn = [2u8; 16];
        let proof = client_proof(&TOKEN, &cn, &sn);
        assert!(verify_client_proof(&TOKEN, &cn, &sn, &proof));
        assert!(!verify_client_proof(&TOKEN, &[9u8; 16], &sn, &proof));
        assert!(!verify_client_proof(&TOKEN, &cn, &[9u8; 16], &proof));
        assert!(!verify_client_proof(&[8u8; 32], &cn, &sn, &proof));
        assert!(!verify_client_proof(&TOKEN, &cn, &sn, &proof[..31]));
    }

    #[test]
    fn both_directions_use_independent_streams() {
        let cn = [3u8; 16];
        let sn = [4u8; 16];
        let mut first = session_cipher(&TOKEN, &cn, &sn);
        let mut second = session_cipher(&TOKEN, &cn, &sn);
        let plain = b"DXS3 header bytes".to_vec();
        let mut cipher = plain.clone();
        first.apply_outgoing(&mut cipher);
        assert_ne!(cipher, plain);
        let mut wrong_direction = cipher.clone();
        second.apply_incoming(&mut wrong_direction);
        assert_ne!(
            wrong_direction, plain,
            "the two directions must not share a keystream"
        );
        let mut decrypt_outgoing = cipher.clone();
        let mut third = session_cipher(&TOKEN, &cn, &sn);
        third.apply_outgoing(&mut decrypt_outgoing);
        assert_eq!(decrypt_outgoing, plain);

        let mut outgoing = b"DXU1 1".to_vec();
        let mut forward = session_cipher(&TOKEN, &cn, &sn);
        forward.apply_incoming(&mut outgoing);
        assert_ne!(outgoing, b"DXU1 1");
        let mut back = outgoing.clone();
        let mut fourth = session_cipher(&TOKEN, &cn, &sn);
        fourth.apply_incoming(&mut back);
        assert_eq!(back, b"DXU1 1");
    }

    #[test]
    fn cipher_state_is_continuous_across_calls() {
        let cn = [5u8; 16];
        let sn = [6u8; 16];
        let mut one = session_cipher(&TOKEN, &cn, &sn);
        let mut whole = vec![0u8; 130];
        one.apply_outgoing(&mut whole);
        let mut split = session_cipher(&TOKEN, &cn, &sn);
        let mut a = vec![0u8; 1];
        let mut b = vec![0u8; 63];
        let mut c = vec![0u8; 66];
        split.apply_outgoing(&mut a);
        split.apply_outgoing(&mut b);
        split.apply_outgoing(&mut c);
        let mut joined = Vec::new();
        joined.extend_from_slice(&a);
        joined.extend_from_slice(&b);
        joined.extend_from_slice(&c);
        assert_eq!(joined.len(), whole.len());
        assert_eq!(whole, joined);
        let mut decrypt = session_cipher(&TOKEN, &cn, &sn);
        decrypt.apply_outgoing(&mut joined);
        assert_eq!(joined, vec![0u8; 130]);
    }
}
