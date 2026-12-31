//! Compatible touch-channel authentication extension (ADR-011) and a
//! dependency-free SHA-256 / HMAC-SHA256 implementation.
//!
//! The wire extension adds one action code (`AUTH = 7`) and never changes the
//! 9-byte records or actions 1..6.  A host with authentication enabled sends a
//! challenge record immediately after accepting a connection:
//!
//! ```text
//! action = 7, x = 0xA001, y = 1, z = challenge_nonce (u32 LE)
//! ```
//!
//! The client answers with four response records (`i = 0..3`):
//!
//! ```text
//! action = 7, x = 0xA101 + i, y = 1, z = proof[4*i..4*i+4] (u32 LE)
//! ```
//!
//! where `proof = HMAC-SHA256(key = secret, msg = AUTH_MSG_PREFIX || nonce_le)[..16]`.

use dx_core::crypto::ChaCha20;
use dx_protocol::touch::TouchRecord;

pub use crate::types::AuthMode;

/// Action code of an authentication record (never collides with actions 1..6).
pub const AUTH_ACTION: u8 = 7;
/// `x` field of a host-to-client challenge record.
pub const AUTH_CHALLENGE_X: u16 = 0xA001;
/// `x` field of the first client-to-host response record; record `i` uses
/// `AUTH_RESPONSE_X_BASE + i`.
pub const AUTH_RESPONSE_X_BASE: u16 = 0xA101;
/// Protocol version carried in the challenge/response `y` field.
pub const AUTH_VERSION: u16 = 1;
/// Length in bytes of the truncated HMAC proof.
pub const AUTH_PROOF_LEN: usize = 16;
/// Number of 9-byte response records that carry the proof.
pub const AUTH_RESPONSE_RECORDS: usize = 4;
/// Domain-separation prefix mixed into the HMAC message.
pub const AUTH_MSG_PREFIX: &[u8] = b"DroidExtend touch auth v1";
/// Domain-separation label for the post-proof touch record key.
pub const TOUCH_KEY_LABEL: &[u8] = b"DXv2 touch c2s key";
/// Domain-separation label for the post-proof touch stream nonce.
pub const TOUCH_NONCE_LABEL: &[u8] = b"DXv2 touch c2s nonce";

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Pure-Rust SHA-256 (FIPS 180-4).
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_H0;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (slot, word) in w.iter_mut().zip(chunk.chunks_exact(4)) {
            *slot = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for (&k, &wi) in SHA256_K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (slot, word) in out.chunks_exact_mut(4).zip(state.iter()) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Pure-Rust HMAC-SHA256 (RFC 2104).
#[must_use]
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut block_key = [0u8; BLOCK];
    if key.len() > BLOCK {
        let hashed = sha256(key);
        block_key[..32].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for ((ip, op), kb) in ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter()) {
        *ip ^= *kb;
        *op ^= *kb;
    }
    let mut inner = Vec::with_capacity(BLOCK + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(BLOCK + inner_hash.len());
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

/// Length-independent constant-time byte comparison.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Compute the 16-byte authentication proof for a challenge nonce:
/// `HMAC-SHA256(secret, AUTH_MSG_PREFIX || nonce_le)[..16]`.
#[must_use]
pub fn proof(secret: &[u8], challenge_nonce: u32) -> [u8; AUTH_PROOF_LEN] {
    let mut message = Vec::with_capacity(AUTH_MSG_PREFIX.len() + 4);
    message.extend_from_slice(AUTH_MSG_PREFIX);
    message.extend_from_slice(&challenge_nonce.to_le_bytes());
    let mac = hmac_sha256(secret, &message);
    let mut out = [0u8; AUTH_PROOF_LEN];
    out.copy_from_slice(&mac[..AUTH_PROOF_LEN]);
    out
}

/// Encode the 9-byte host-to-client challenge record for `nonce`.
#[must_use]
pub fn challenge_record(nonce: u32) -> [u8; 9] {
    TouchRecord::new(AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_VERSION, nonce).encode()
}

/// Encode the four 9-byte client-to-host response records carrying `proof`.
#[must_use]
pub fn response_records(proof: &[u8; AUTH_PROOF_LEN]) -> [[u8; 9]; AUTH_RESPONSE_RECORDS] {
    let mut out = [[0u8; 9]; AUTH_RESPONSE_RECORDS];
    for (index, slot) in out.iter_mut().enumerate() {
        let offset = index * 4;
        let chunk = [
            proof[offset],
            proof[offset + 1],
            proof[offset + 2],
            proof[offset + 3],
        ];
        let z = u32::from_le_bytes(chunk);
        let x = AUTH_RESPONSE_X_BASE + index as u16;
        *slot = TouchRecord::new(AUTH_ACTION, x, AUTH_VERSION, z).encode();
    }
    out
}

/// Parse a 9-byte challenge record, returning its nonce when the action,
/// challenge marker and version all match.
#[must_use]
pub fn parse_challenge(record: &[u8; 9]) -> Option<u32> {
    let rec = TouchRecord::decode(record).ok()?;
    if rec.action == AUTH_ACTION && rec.x == AUTH_CHALLENGE_X && rec.y == AUTH_VERSION {
        Some(rec.z)
    } else {
        None
    }
}

/// Parse a 9-byte response record, returning `(chunk_index, x, z)`.
///
/// The caller must still verify that `chunk_index` arrives in order
/// (`0, 1, 2, 3`) and that the reassembled proof matches.
#[must_use]
pub fn parse_response(record: &[u8; 9]) -> Option<(usize, u16, u32)> {
    let rec = TouchRecord::decode(record).ok()?;
    if rec.action != AUTH_ACTION || rec.y != AUTH_VERSION {
        return None;
    }
    let offset = rec.x.checked_sub(AUTH_RESPONSE_X_BASE)?;
    if offset >= AUTH_RESPONSE_RECORDS as u16 {
        return None;
    }
    Some((offset as usize, rec.x, rec.z))
}

/// ChaCha20 stream the phone applies to every 9-byte touch record once the
/// four proof records have been accepted. The PC removes it in the same
/// order with `server.rs`'s connection cipher.
#[must_use]
pub fn touch_cipher(secret: &[u8], challenge_nonce: u32) -> ChaCha20 {
    let nonce_le = challenge_nonce.to_le_bytes();
    let key = hmac_sha256(secret, &[TOUCH_KEY_LABEL, &nonce_le[..]].concat());
    let derived = hmac_sha256(secret, &[TOUCH_NONCE_LABEL, &nonce_le[..]].concat());
    let mut nonce = [0u8; dx_protocol::secure::CIPHER_NONCE_LEN];
    nonce.copy_from_slice(&derived[..dx_protocol::secure::CIPHER_NONCE_LEN]);
    ChaCha20::with_nonce(key, nonce)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }

    fn unhex(text: &str) -> Vec<u8> {
        let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        assert_eq!(clean.len() % 2, 0);
        let mut out = Vec::with_capacity(clean.len() / 2);
        for pair in clean.chunks_exact(2) {
            let hi = (pair[0] as char).to_digit(16).expect("hex") as u8;
            let lo = (pair[1] as char).to_digit(16).expect("hex") as u8;
            out.push((hi << 4) | lo);
        }
        out
    }

    #[test]
    fn sha256_standard_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Two-block message (RFC 4231 test key material hashed for good measure).
        let long = vec![b'a'; 1000];
        assert_eq!(
            hex(&sha256(&long)),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn hmac_sha256_rfc4231_vectors() {
        let key = [0x0bu8; 20];
        assert_eq!(
            hex(&hmac_sha256(&key, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // RFC 4231 case 2: key = "Jefe", data = "what do ya want for nothing?".
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Key longer than the 64-byte block must be hashed first (RFC 4231 case 6).
        let long_key = [0xaau8; 131];
        let data = b"Test Using Larger Than Block-Size Key - Hash Key First";
        assert_eq!(
            hex(&hmac_sha256(&long_key, data)),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn deterministic_auth_vector_from_contract() {
        let secret: Vec<u8> = (0u8..=31).collect();
        let nonce: u32 = 0x1122_3344;
        let mut message = AUTH_MSG_PREFIX.to_vec();
        message.extend_from_slice(&nonce.to_le_bytes());
        assert_eq!(
            hex(&message),
            "44726f6964457874656e6420746f756368206175746820763144332211"
        );
        assert_eq!(
            hex(&hmac_sha256(&secret, &message)),
            "f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f"
        );
        let p = proof(&secret, nonce);
        assert_eq!(hex(&p), "f1025801822045d2e282f36783648e02");
        assert_eq!(hex(&challenge_record(nonce)), "0701a0010044332211");
        let responses = response_records(&p);
        assert_eq!(
            responses.iter().map(|r| hex(r)).collect::<Vec<_>>(),
            vec![
                "0701a10100f1025801",
                "0702a10100822045d2",
                "0703a10100e282f367",
                "0704a1010083648e02",
            ]
        );
    }

    #[test]
    fn challenge_and_response_parse_roundtrip() {
        let nonce = 0xDEAD_BEEF;
        let challenge = challenge_record(nonce);
        assert_eq!(challenge[0], AUTH_ACTION);
        assert_eq!(parse_challenge(&challenge), Some(nonce));

        let mut wrong_action = challenge;
        wrong_action[0] = 1;
        assert_eq!(parse_challenge(&wrong_action), None);
        let mut wrong_x = challenge;
        wrong_x[1] = 0;
        assert_eq!(parse_challenge(&wrong_x), None);
        let mut wrong_version = challenge;
        wrong_version[3] = 2;
        assert_eq!(parse_challenge(&wrong_version), None);

        let p: [u8; 16] = [
            0x10, 0x11, 0x12, 0x13, 0x20, 0x21, 0x22, 0x23, 0x30, 0x31, 0x32, 0x33, 0x40, 0x41,
            0x42, 0x43,
        ];
        let records = response_records(&p);
        for (i, record) in records.iter().enumerate() {
            let (index, x, z) = parse_response(record).expect("valid response");
            assert_eq!(index, i);
            assert_eq!(x, AUTH_RESPONSE_X_BASE + i as u16);
            let offset = i * 4;
            assert_eq!(
                z.to_le_bytes(),
                [p[offset], p[offset + 1], p[offset + 2], p[offset + 3]]
            );
        }

        // Out-of-range x, wrong version and ordinary touch actions are rejected.
        let mut high = records[3];
        high[1] = (AUTH_RESPONSE_X_BASE + 4) as u8;
        high[2] = ((AUTH_RESPONSE_X_BASE + 4) >> 8) as u8;
        assert_eq!(parse_response(&high), None);
        let mut lower = records[0];
        lower[1] = (AUTH_CHALLENGE_X & 0xFF) as u8;
        lower[2] = (AUTH_CHALLENGE_X >> 8) as u8;
        assert_eq!(parse_response(&lower), None);
        let mut bad_version = records[0];
        bad_version[3] = 2;
        assert_eq!(parse_response(&bad_version), None);
        let mut down = records[0];
        down[0] = 1;
        assert_eq!(parse_response(&down), None);
        assert_eq!(parse_challenge(&records[0]), None);
    }

    #[test]
    fn proof_changes_with_secret_nonce_and_is_truncated_hmac() {
        let secret = [7u8; 32];
        let a = proof(&secret, 1);
        let b = proof(&secret, 2);
        let c = proof(&[8u8; 32], 1);
        assert_ne!(a, b);
        assert_ne!(a, c);
        let mut message = AUTH_MSG_PREFIX.to_vec();
        message.extend_from_slice(&1u32.to_le_bytes());
        let full = hmac_sha256(&secret, &message);
        assert_eq!(&a[..], &full[..AUTH_PROOF_LEN]);
        // Short and empty secrets are still valid HMAC keys.
        assert_ne!(proof(b"", 1), proof(b"x", 1));
    }

    #[test]
    fn constant_time_compare_behaves_like_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn touch_cipher_is_a_continuous_roundtrip_stream() {
        let secret = [7u8; 32];
        let nonce = 0x1122_3344u32;
        let plain = TouchRecord::new(1, 10, 20, 0).encode();

        let mut tx = touch_cipher(&secret, nonce);
        let mut ciphertext = plain;
        tx.apply(&mut ciphertext);
        assert_ne!(ciphertext, plain);

        // The PC decrypts each 9-byte record as it arrives; two records in one
        // chunk and two separate chunks must both round-trip.
        let mut whole = touch_cipher(&secret, nonce);
        let mut pair = [0u8; 18];
        pair[..9].copy_from_slice(&ciphertext);
        pair[9..].copy_from_slice(&ciphertext);
        whole.apply(&mut pair);
        assert_eq!(&pair[..9], &plain);
        assert_ne!(&pair[9..], &plain);

        let mut split = touch_cipher(&secret, nonce);
        let mut first = ciphertext;
        let mut second = ciphertext;
        split.apply(&mut first);
        split.apply(&mut second);
        assert_eq!(first, plain);
        assert_eq!(&second, &pair[9..]);

        // A different challenge nonce or secret derives a different stream.
        let mut other_nonce = touch_cipher(&secret, nonce ^ 1);
        let mut bytes = plain;
        other_nonce.apply(&mut bytes);
        assert_ne!(bytes, ciphertext);
        let mut other_secret = touch_cipher(&[8u8; 32], nonce);
        let mut bytes = plain;
        other_secret.apply(&mut bytes);
        assert_ne!(bytes, ciphertext);
    }

    #[test]
    fn contract_constants_match() {
        assert_eq!(AUTH_ACTION, 7);
        assert_eq!(AUTH_CHALLENGE_X, 0xA001);
        assert_eq!(AUTH_RESPONSE_X_BASE, 0xA101);
        assert_eq!(AUTH_VERSION, 1);
        assert_eq!(AUTH_PROOF_LEN, 16);
        assert_eq!(AUTH_RESPONSE_RECORDS, 4);
        assert_eq!(AUTH_MSG_PREFIX, b"DroidExtend touch auth v1");
        let _ = unhex("00ff");
    }
}
