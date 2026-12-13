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

## M08e — Internal PXAE v1 key and AAD provider

The binary oracle is the unchanged decryptBuffer in encryptionFormat.ts,
with digestAssociatedData and bindAssociatedData from associatedData.ts.

| Profile | Derivation and algorithm selection |
| --- | --- |
| EncryptionPlugin 4.0.0, direct PXAE v1 | HKDF-SHA-256. The 32-byte master is IKM; bytes 12..28 of the parsed global header are the 16-byte salt. Expand to 32 bytes with UTF-8 info consisting of `PipeX AEAD framed v1:` immediately followed by the incoming algorithm name (`aes-256-gcm` or `chacha20-poly1305`). |
| PostQuantumEncryptionPlugin 1.0.0, inner PXAE v1 in PXKQ v1 | Same derivation, with one NUL byte and SHA-512 of the complete outer header appended to info. The inner header algorithm must match the configured algorithm; the real PXKQ caller configures AES-256-GCM. The digest covers the six-byte outer prefix and all encapsulation bytes. SHA-512 receives the raw bytes, without an additional label. |
| Unversioned legacy encryption | Uses the master directly. The framed HKDF and frame AAD have no legacy counterpart. The existing caller's legacy policy remains authoritative. |
| KMS EncryptionPlugin 2.1.0, PXKM v1 | Separate format and key source; it shares the associated-data digest helper but authenticates a different header. This provider is for PXAE. |

Associated data is optional. A supplied Uint8Array (including a Buffer) is
limited to 65536 bytes inclusive. Hash only the caller's view. The snapshot
is SHA-512 of UTF-8 `PipeX associated data v1`, one NUL, and the raw bytes.
Absence omits the binding entirely; empty input produces the 64-byte digest
of the domain and NUL. This binding is independent of HKDF. The existing
frame_aad helper concatenates 28 original global header bytes, the optional
binding, and 13 original frame header bytes, producing 41 or 105 bytes.
The same rule covers data and authenticated final frames. The enclosing
reader enforces frame and input limits and validates the PXKQ suite/header
before passing a context. Hashing borrows the input and has fixed-size state.

The shared contract fixture is `test/fixtures/pxae-key-aad.txt`.
It contains synthetic known answers generated with Node crypto. The master
is bytes 00..1f; the salt is 10..1f. Data is 00ff41 followed by an empty
final frame. Context suite N consists of its PXKQ v1 prefix and its suite's
ciphertext length filled with byte N. These bytes exercise context binding
only. A separate empty-context helper vector captures the difference between
an empty Buffer and undefined; an empty context cannot be a valid PXKQ
header. Binary caller AAD is 00ff41; the maximum-size vector uses 65536
copies of a5. Each fixture specifies a derived key, optional binding, both
complete frame AADs and a packet accepted by the original TS reader.
The test compiles the internal TS reader into a temporary directory.
Rust reads the same fixtures and compares bytes without implementing AEAD.
KEM validity, native tag verification, secure salt generation and streaming
are outside this evidence.

Cargo added RustCrypto hkdf 0.13.0 with default features disabled; its HMAC
dependency was already locked. zeroize 1.9.2 became a direct dependency.
Both declare Rust 1.85 and dual MIT/Apache-2.0 licensing and built under
Rust 1.88.0. Caller keys are borrowed. The provider clears its extracted PRK
and zeroizes the owned derived-key buffer on drop. The key wrapper has no
Debug implementation. This covers the provider-owned buffers; wiping every
library/compiler temporary has not been established.

The [RustSec database snapshot](https://github.com/RustSec/advisory-db/tree/9af89d8dc6de67777f9d58b78106c8add835ea2b/crates)
contained no package entries for hkdf, hmac or zeroize. For shared
dependencies, the resolved sha2 0.11.3, cmov 0.5.4 and ctutils 0.4.9
meet the respective patched ranges >=0.9.8, >=0.4.4 and >=0.4.4 in
[RUSTSEC-2021-0100](https://rustsec.org/advisories/RUSTSEC-2021-0100.html),
[RUSTSEC-2026-0003](https://rustsec.org/advisories/RUSTSEC-2026-0003.html)
and [RUSTSEC-2026-0385](https://rustsec.org/advisories/RUSTSEC-2026-0385.html).
This was a scoped dependency check on 2026-12-13.
