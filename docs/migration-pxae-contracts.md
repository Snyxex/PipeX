# M05a — PXAE encryption compatibility and structural core

Development continues on migration/pipex-v2 (PR #50), with Node.js >=24.
Reference: EncryptionPlugin 4.0.0, encryptionFormat.ts, encryptionEnvelope.ts,
associatedData.ts and the existing security tests.

## Exact wire version

The plugin version is 4.0.0, but PXAE uses wire version 1. Do not increment it
as part of the migration. Global header (28 bytes): ASCII PXAE, version (1),
algorithm (1=AES-256-GCM, 2=ChaCha20-Poly1305), two zero reserved bytes,
u32 big-endian maximum plaintext frame size, and 16-byte random salt.
Each frame has a 13-byte header (type, u64 BE sequence, u32 BE ciphertext
length), followed by ciphertext and a 16-byte authentication tag.
Data type is 1, final type is 2. Final ciphertext length is zero, the final
frame is authenticated, and trailing data is forbidden. Zero-length data
frames are accepted by the existing reader. Writer defaults to 64 KiB,
bounded by maxFrameBytes minus 29 bytes of frame overhead.

## Cryptographic compatibility (not implemented in Rust here)

- Input master key is exactly 32 bytes. Derive a per-packet 32-byte key with
  HKDF-SHA-256 and the packet salt; info is UTF-8 "PipeX AEAD framed v1:"
  followed by the algorithm name. For keyContext, append a zero byte and
  SHA-512 of the enclosing header; enforce the configured algorithm match
  in this case.
- Nonce is 12 bytes, four zero bytes followed by the u64 BE sequence.
  Encryption must use a secure random fresh salt; never expose a fixed-salt
  production API. Use reviewed AEAD and HKDF implementations.
- Frame AAD is global header, optional 64-byte associated-data binding,
  then frame header. Binding is SHA-512 of UTF-8 domain
  "PipeX associated data v1" followed by NUL and caller bytes (up to 65536).
  Absent and empty associated data differ. Snapshot at configuration.
- Direct framed decryption dispatches by incoming algorithm; keyContext
  restricts that choice. Legacy unversioned reader uses algorithm byte,
  12-byte IV, 16-byte tag and ciphertext. Legacy is never written.
  Preserve distinct binary (disabled) and stream (enabled when unset)
  defaults, explicit policy, no legacy for bound AAD or keyContext, and
  no fallback from malformed PXAE magic. Any deliberate policy change
  requires separate approval.
- Authenticate each frame before releasing plaintext. Binary decryption
  returns nothing on any failure; streaming may have delivered earlier
  authenticated frames and terminal success is the whole-message commit.
  Wipe owned secret and pending plaintext buffers on all paths; use
  dependency APIs for constant-time authentication and zeroization.

## Implemented review unit

Native pxae_wire plans encoded size using checked arithmetic and validates
complete framed packet structure without allocation. It checks aggregate
budgets, header fields, sequence, type, frame lengths, data-frame count,
mandatory final marker and trailing data. It does NOT authenticate tags,
derive keys, encrypt/decrypt, handle legacy input or implement streaming.
Structural success cannot authorize use of a packet.

Two historical PXAE packets were extracted from the existing npm 1.0.4
compatibility fixture into test/fixtures/pxae-wire.txt. Five Rust tests
exercise structure and sizing, invalid sequence/type, all truncated
prefixes, trailing bytes, limits and structurally valid tampered tags.

Next: reviewed crypto dependencies with generated Cargo.lock, native AEAD
and key derivation, exact legacy and AAD interoperability, streaming and
NAPI integration. PXKM and PXKQ are separate review units. Rust tests,
formatting and Clippy remain unexecuted in the authoring environment.
Production remains TypeScript. No merge or release.

## M05b — Provider context preparation

The core now exposes borrowed single-frame parsing, exact sequence nonce bytes,
HKDF info prefixes and fixed-size AAD assembly (41 bytes without binding,
105 with binding). The single-frame parser does not replace aggregate packet
validation. It does not authenticate ciphertext. The SHA-512 binding, HKDF,
secure randomness, actual AEAD operations and secret zeroization remain pending.
Four additional Rust tests exercise the historical packet frames and exact
context bytes. Tests have not been executed in the authoring environment.
