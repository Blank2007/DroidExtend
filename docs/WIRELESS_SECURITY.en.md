# Wireless transport encryption and token storage (v3.6 security hardening)

Status: implemented (release-review findings #1 and #8 for 3.5.0). Chinese version: [WIRELESS_SECURITY.md](WIRELESS_SECURITY.md).

## 1. Scope

- **Wireless sessions always use this layer.** USB sessions go through the `adb reverse` `127.0.0.1` tunnel: video still uses the old plaintext `DXH1` protocol. Touch is encrypted (the same ChaCha20 layer as wireless) only when the phone has a touch secret configured and completes the challenge–response; the default USB touch without a secret stays plaintext legacy records.
- Both the wireless video channel (TCP 27183) and the wireless touch channel (TCP 27184) require the 32-byte access token saved at pairing. The token is the authentication secret and the seed for every session key.
- Wireless discovery (UDP 27185), pairing request/response and `connect_req` are outside this layer; none of them carries the token.
- Goal: the token itself, the video payload, touch coordinates, uplink statistics and log text no longer appear in clear text on the wire.

## 2. Video channel v2 handshake (wireless)

Notation: `cn` = client 16-byte random value, `sn` = server 16-byte random value, `token` = the paired 32-byte access token.
All hex is **lowercase**, every line ends with `\n`, and a single line is at most 128 bytes including its LF.

```
phone                                   PC
 │  DXH2 <hz>\n                          │  first line: panel refresh rate, same format as DXH1 (0..1000)
 │  DXA2 <cn 32hex>\n                    │  client random value
 │                                       │  validates format, generates sn
 │                        DXC2 <sn 32hex>\n
 │  DXP2 <proof 64hex>\n                 │  proof = HMAC-SHA256(token, "DXv2 client proof" || cn || sn)
 │                                       │  constant-time comparison; failure counts toward the per-IP limiter and closes
 │                        (every PC→phone byte from here on is ciphertext)
 │                        <DXS3 video handshake header + note> (ciphertext)
 │                        <frame header + access unit>… (ciphertext)
 │  (every phone→PC byte from here on is ciphertext)
 │  <DXU1/DXL1/DXP1/DXK1 lines>… (ciphertext)
```

- The PC turns sending encryption on as soon as `DXP2` is verified; the phone turns both directions on right after sending `DXP2`.
  The `DXS3/DXS2` handshake header that follows is therefore ciphertext too. The phone no longer sends a `DXA1` line and no longer repeats `DXH1` after the handshake.
- An old client (`DXH1` + `DXA1` plaintext token) is rejected on the wireless port; the log says the peer is an old version and the phone app should be updated. Neither the token nor the handshake content is ever logged.
- Timeouts: the three client lines share one 1.5 s `AUTH_TIMEOUT` deadline. An over-long line, a malformed line or a mismatch closes the connection and counts toward the existing per-IP limiter (5 failures / 5 s → 10 s block).

### 2.1 Key derivation

`derive_key(key, label, context) = HMAC-SHA256(key, label || context)` (`dx-core::crypto::derive_key`).

| Purpose | Formula |
| --- | --- |
| phone→PC key | `HMAC-SHA256(token, "DXv2 c2s key" ‖ cn ‖ sn)` |
| PC→phone key | `HMAC-SHA256(token, "DXv2 s2c key" ‖ cn ‖ sn)` |
| phone→PC ChaCha20 nonce | first 12 bytes of `HMAC-SHA256(token, "DXv2 c2s nonce" ‖ cn ‖ sn)` |
| PC→phone ChaCha20 nonce | first 12 bytes of `HMAC-SHA256(token, "DXv2 s2c nonce" ‖ cn ‖ sn)` |
| client proof `proof` | `HMAC-SHA256(token, "DXv2 client proof" ‖ cn ‖ sn)` |

### 2.2 Cipher

- ChaCha20 (RFC 8439) stream cipher: 32-byte key, 96-bit nonce, initial block counter 0. Implementation in `rust/dx-core/src/crypto.rs`
  (RFC 8439 §2.3.2 and §2.4.2 standard vectors) and the byte-identical Android `ChaCha20.java`.
- Each direction has its own key and nonce; the counter advances monotonically across arbitrary read/write chunking while keeping the offset inside a block. Ciphertext is as long as plaintext; no padding.
- The counter is 32-bit: up to 256 GiB per direction before wrap (about 14 hours at 40 Mbps). Keys live for one connection; a reconnect uses fresh random values and new keys.
- No forward secrecy (keys derive from the long-term token). An ECDH exchange would be a later stage.

## 3. Wireless touch channel

The existing challenge–response authentication is kept (4-byte random nonce → 16-byte HMAC proof in `dx-input/src/auth.rs`).
**After the proof passes**, every 9-byte touch record the phone sends becomes ChaCha20 ciphertext. The challenge and proof records stay plaintext (the proof never reveals the token).

| Purpose | Formula |
| --- | --- |
| key | `HMAC-SHA256(secret, "DXv2 touch c2s key" ‖ nonce_le)`; `secret` is the touch auth secret (the same access token for a wireless session) |
| nonce | first 12 bytes of `HMAC-SHA256(secret, "DXv2 touch c2s nonce" ‖ nonce_le)` |

- `nonce_le` is the 4-byte little-endian value inside the challenge record of that connection. Right after verifying the fourth proof record the PC decrypts the bytes that remain in the same read loop and every byte after them. The phone switches to encrypted writes right after the four proof records.
- PC→phone traffic is still just the one plaintext challenge record; no further control records are exchanged once encrypted.
- The USB session's touch service runs in `AuthMode::Compat`: touch is encrypted with the same scheme when the phone has a touch secret and completes the challenge–response; a legacy client that does not authenticate is allowed through in plaintext.

## 4. Token storage

### 4.1 PC: `D:\DroidExtend\data\wireless.json`

- The `token` field of every paired device is protected with DPAPI (`CryptProtectData`, current-Windows-user scope, `CRYPTPROTECT_UI_FORBIDDEN`) and written as `dpapi:v1:<hex>` (the hex form of the DPAPI blob). In memory and on the wire the token is still the original 32 bytes.
- Reading accepts `dpapi:v1:` ciphertext, the old 64-character hex plaintext and the old byte array. When legacy plaintext is found the whole file is rewritten protected immediately; if that rewrite fails only an error is logged and the old file stays untouched — no new plaintext is ever written.
- Every save encrypts all tokens first; if protection fails the file is not written (an error is returned) and the store never falls back to plaintext. The same applies on non-Windows platforms or when DPAPI is unavailable.
- If decryption fails (another Windows user, tampered file) that device is skipped with an error line (never the token); the other devices are unaffected.
- Windows standard library only (`crypt32.dll`), no new dependencies.

### 4.2 Android paired PCs (`LanClient` SharedPreferences)

- The token is encrypted with a non-exportable AES-256-GCM key held by the Android Keystore (alias `droidextend.pairing.v1`) and stored as `enc:v1:<base64(iv ‖ ciphertext)>` (12-byte random IV, a fresh IV for every write). Non-secret fields such as `paired_at` and addresses stay plaintext.
- A legacy 64-hex plaintext token from an older version is encrypted and written back on first read; if that rewrite fails only a log line is written and the old data is left untouched.
- On save, if any token cannot be encrypted the whole write is abandoned (no new plaintext is ever stored). If decryption fails (damaged ciphertext, another device, an invalidated key) that entry is skipped with a token-free warning; the other entries are still read.
- A device without a token has nothing to encrypt; forgetting a device deletes the ciphertext along with the entry.

## 5. Testing and acceptance

- `cargo test -p dx-core crypto::`: ChaCha20 standard vectors, chunked stream, key derivation.
- `dx-session` `tests/wireless_auth.rs` covers the v2 handshake: `v2_handshake_is_accepted_and_encrypts_the_header`, `v2_lines_split_across_packets_are_reassembled`, `v2_handshake_tolerates_crlf`, `without_token_legacy_hello_is_unchanged`, `legacy_hello_is_rejected_with_an_update_hint`, `wrong_proof_is_rejected_without_leaking_secrets`, `missing_proof_times_out_and_closes`, `malformed_handshake_lines_are_rejected`, `peer_closing_before_handshake_ends_is_rejected`, `fifth_failure_blocks_source_and_block_expires_with_clock`, `rejected_peer_does_not_displace_existing_wireless_client`, `uplink_bytes_after_proof_are_not_lost`, `preaccepted_connection_is_served_without_reconnecting`.
- `dx-input` `tests/wireless_bind.rs` covers encrypted touch records after authentication via `send_secure_record`; `dx-lan` storage tests cover the DPAPI round-trip, legacy plaintext migration and decryption-failure fallback.
- Android JVM: `SecureStreamTest` 125 checks (ChaCha20 frames, touch and decrypting stream), `PairingVaultTest` 63 checks (Keystore wrapping, plaintext migration, failure paths).
- Device check (2026-12-31): the old 3.5.0 `wireless.json` was migrated to `dpapi:v1:` on first launch; after re-pairing, wireless video used v2 (PC log "手机握手通过" (phone handshake passed), phone log `v2 handshake sent; channel encrypted`) and touch stopped the session through the encrypted channel; reopening the phone app reconnected automatically with a fresh random handshake; USB video and touch kept working.
