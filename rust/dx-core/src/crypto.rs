//! Dependency-free SHA-256, HMAC-SHA256, constant-time comparison and hex
//! helpers shared by the wireless LAN pairing code and the touch-channel
//! authentication.
//!
//! The SHA-256 and HMAC-SHA256 implementations follow FIPS 180-4 and RFC 2104
//! respectively and are byte-for-byte compatible with the private copies that
//! previously lived inside `dx-input` and with the Android (Java) side of the
//! wireless pairing protocol.
//!
//! Nothing in this module logs its inputs: callers pass pairing codes and
//! tokens and must keep them out of logs themselves.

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
///
/// Returns the 32-byte digest of `data`. The implementation never allocates
/// beyond the padded copy of the input and never panics.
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
///
/// Keys longer than the 64-byte SHA-256 block size are hashed first; keys of
/// any other length (including empty) are zero-padded to the block size.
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

/// Constant-time byte comparison for secrets (tokens, proofs and MACs).
///
/// Returns `true` when both slices have the same length and identical bytes.
/// Differing lengths return `false` immediately; for equal lengths the loop
/// always visits every byte, so the timing does not reveal the first differing
/// position.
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

/// Encode `bytes` as a lowercase hexadecimal string (two characters per byte).
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Decode a hexadecimal string into bytes.
///
/// Both uppercase and lowercase ASCII digits are accepted. Returns `None` when
/// the input has an odd length or contains a non-hexadecimal character.
#[must_use]
pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// ChaCha quarter round (RFC 8439 §2.1) applied to four indexes of `state`.
fn chacha_quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(7);
}

/// ChaCha20 block function (RFC 8439 §2.3) with a 32-bit counter and a
/// 96-bit nonce.
///
/// The 32-byte key and the 12-byte nonce are read as little-endian 32-bit
/// words; the 64-byte output is serialized the same way.
#[must_use]
pub fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut initial = [0u32; 16];
    initial[0] = 0x6170_7865;
    initial[1] = 0x3320_646e;
    initial[2] = 0x7962_2d32;
    initial[3] = 0x6b20_6574;
    for (slot, chunk) in initial[4..12].iter_mut().zip(key.chunks_exact(4)) {
        *slot = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    initial[12] = counter;
    for (slot, chunk) in initial[13..16].iter_mut().zip(nonce.chunks_exact(4)) {
        *slot = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    let mut state = initial;
    for _ in 0..10 {
        chacha_quarter_round(&mut state, 0, 4, 8, 12);
        chacha_quarter_round(&mut state, 1, 5, 9, 13);
        chacha_quarter_round(&mut state, 2, 6, 10, 14);
        chacha_quarter_round(&mut state, 3, 7, 11, 15);
        chacha_quarter_round(&mut state, 0, 5, 10, 15);
        chacha_quarter_round(&mut state, 1, 6, 11, 12);
        chacha_quarter_round(&mut state, 2, 7, 8, 13);
        chacha_quarter_round(&mut state, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for (index, word) in state.iter().enumerate() {
        let sum = word.wrapping_add(initial[index]).to_le_bytes();
        out[index * 4..index * 4 + 4].copy_from_slice(&sum);
    }
    out
}

/// Continuous ChaCha20 keystream (RFC 8439 §2.4) with one key and nonce.
///
/// The first block uses counter 0; every following 64-byte block increments
/// the counter by one. `apply` may be called with arbitrary chunk sizes and
/// keeps the unused tail of the current block, so a byte stream can be split
/// at any boundary (TCP reads/writes) without changing the keystream.
pub struct ChaCha20 {
    key: [u8; 32],
    nonce: [u8; 12],
    next_counter: u32,
    block: [u8; 64],
    /// Bytes of `block` already consumed; `64` means a new block is needed.
    used: usize,
}

impl std::fmt::Debug for ChaCha20 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ChaCha20 { <redacted> }")
    }
}

impl ChaCha20 {
    /// Keystream with an all-zero nonce (the DroidExtend stream protocol uses
    /// a fresh key per direction instead of a nonce).
    #[must_use]
    pub fn new(key: [u8; 32]) -> Self {
        Self::with_nonce(key, [0u8; 12])
    }

    /// Keystream with an explicit 96-bit nonce, starting at counter 0.
    #[must_use]
    pub fn with_nonce(key: [u8; 32], nonce: [u8; 12]) -> Self {
        Self {
            key,
            nonce,
            next_counter: 0,
            block: [0u8; 64],
            used: 64,
        }
    }

    /// XOR the next keystream bytes into `data` (encryption and decryption are
    /// the same operation).
    pub fn apply(&mut self, data: &mut [u8]) {
        let mut offset = 0usize;
        while offset < data.len() {
            if self.used >= 64 {
                self.block = chacha20_block(&self.key, self.next_counter, &self.nonce);
                self.next_counter = self.next_counter.wrapping_add(1);
                self.used = 0;
            }
            let take = (64 - self.used).min(data.len() - offset);
            for index in 0..take {
                data[offset + index] ^= self.block[self.used + index];
            }
            self.used += take;
            offset += take;
        }
    }

    /// Return a copy of `data` XORed with the next keystream bytes.
    #[must_use]
    pub fn xor(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = data.to_vec();
        self.apply(&mut out);
        out
    }
}

/// Derive a purpose-bound 32-byte key from `key`, a domain-separation `label`
/// and the handshake `context` (nonces, nonce and proof) with HMAC-SHA256.
///
/// The label must be a constant, unique string per purpose; `context` is the
/// concatenation of the public handshake values both sides already know.
#[must_use]
pub fn derive_key(key: &[u8], label: &[u8], context: &[u8]) -> [u8; 32] {
    let mut data = Vec::with_capacity(label.len() + context.len());
    data.extend_from_slice(label);
    data.extend_from_slice(context);
    hmac_sha256(key, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_standard_vectors() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex_encode(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let long = vec![b'a'; 1000];
        assert_eq!(
            hex_encode(&sha256(&long)),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn hmac_sha256_rfc4231_vectors() {
        let key = [0x0bu8; 20];
        assert_eq!(
            hex_encode(&hmac_sha256(&key, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex_encode(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let long_key = [0xaau8; 131];
        let data = b"Test Using Larger Than Block-Size Key - Hash Key First";
        assert_eq!(
            hex_encode(&hmac_sha256(&long_key, data)),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn constant_time_compare_behaves_like_eq() {
        assert!(constant_time_eq(b"", b""));
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"", b"a"));
    }

    #[test]
    fn hex_roundtrip_and_errors() {
        assert_eq!(hex_encode(&[]), "");
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(
            hex_decode("000fa5ff").expect("valid lowercase hex"),
            vec![0x00, 0x0f, 0xa5, 0xff]
        );
        assert_eq!(
            hex_decode("0FA5ff").expect("mixed-case hex"),
            vec![0x0f, 0xa5, 0xff]
        );
        assert_eq!(hex_decode("").expect("empty hex"), Vec::<u8>::new());
        assert!(hex_decode("abc").is_none());
        assert!(hex_decode("zz").is_none());
        assert!(hex_decode("00 11").is_none());
        assert!(hex_decode("0x00").is_none());
    }

    #[test]
    fn chacha20_block_matches_rfc8439_section_2_3_2() {
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let nonce = [
            0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x4a, 0x00, 0x00, 0x00, 0x00,
        ];
        let block = chacha20_block(&key, 1, &nonce);
        assert_eq!(
            hex_encode(&block),
            concat!(
                "10f1e7e4d13b5915500fdd1fa32071c4",
                "c7d1f4c733c068030422aa9ac3d46c4e",
                "d2826446079faa0914c2d705d98b02a2",
                "b5129cd1de164eb9cbd083e8a2503c4e"
            )
        );
    }

    #[test]
    fn chacha20_encryption_matches_rfc8439_section_2_4_2() {
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let nonce = [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4a, 0x00, 0x00, 0x00, 0x00,
        ];
        let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        // The RFC vector starts at counter 1; our stream starts at 0, so feed
        // one discarded block first and then the real keystream.
        let mut cipher = ChaCha20::with_nonce(key, nonce);
        let mut skipped = [0u8; 64];
        cipher.apply(&mut skipped);
        let mut data = plaintext.to_vec();
        cipher.apply(&mut data);
        assert_eq!(
            hex_encode(&data),
            concat!(
                "6e2e359a2568f98041ba0728dd0d6981",
                "e97e7aec1d4360c20a27afccfd9fae0b",
                "f91b65c5524733ab8f593dabcd62b357",
                "1639d624e65152ab8f530c359f0861d8",
                "07ca0dbf500d6a6156a38e088a22b65e",
                "52bc514d16ccf806818ce91ab7793736",
                "5af90bbf74a35be6b40b8eedf2785e42",
                "874d"
            )
        );
    }

    #[test]
    fn chacha20_stream_survives_arbitrary_chunk_boundaries() {
        let key = [7u8; 32];
        let mut whole = vec![0u8; 300];
        let mut one_shot = ChaCha20::new(key);
        one_shot.apply(&mut whole);
        let mut piecewise = vec![0u8; 300];
        let mut cipher = ChaCha20::new(key);
        for (offset, chunk) in [
            (0usize, 1usize),
            (1, 63),
            (64, 64),
            (128, 3),
            (131, 100),
            (231, 69),
        ] {
            cipher.apply(&mut piecewise[offset..offset + chunk]);
        }
        assert_eq!(whole, piecewise);
        assert_ne!(whole, vec![0u8; 300]);
        // A fresh keystream with the same key decrypts the chunked output.
        let mut decrypt = ChaCha20::new(key);
        decrypt.apply(&mut piecewise);
        assert_eq!(piecewise, vec![0u8; 300]);
        // xor() returns a fresh ciphertext and advances the same stream.
        let mut a = ChaCha20::new(key);
        let mut b = ChaCha20::new(key);
        let left = a.xor(b"hello");
        let right = b.xor(b"hello");
        assert_eq!(left, right);
        let mut fresh = ChaCha20::new(key);
        assert_eq!(fresh.xor(&left), b"hello");
    }

    #[test]
    fn derive_key_binds_label_and_context() {
        let key = [3u8; 32];
        let first = derive_key(&key, b"label-a", b"context");
        let same = derive_key(&key, b"label-a", b"context");
        let other_label = derive_key(&key, b"label-b", b"context");
        let other_context = derive_key(&key, b"label-a", b"contexu");
        assert_eq!(first, same);
        assert_ne!(first, other_label);
        assert_ne!(first, other_context);
        assert_eq!(first, hmac_sha256(&key, b"label-acontext"));
    }
}
