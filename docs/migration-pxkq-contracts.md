# M05d — PXKQ post-quantum envelope

Reference: PostQuantumEncryptionPlugin 1.0.0, postQuantumEncryption.ts,
encryptionEnvelope.ts, encryptionFormat.ts. Node.js >=24.

Wire version 1: PXKQ magic, version byte, suite byte, fixed-size KEM
ciphertext, followed by a PXAE v1 AES-256-GCM packet.

| Suite | ID | KEM ciphertext bytes |
| --- | --- | --- |
| ML-KEM-768 | 1 | 1088 |
| MLKEM768-X25519 (X-Wing) | 2 | 1120 |
| ML-KEM-512 | 3 | 768 |
| ML-KEM-1024 | 4 | 1568 |

The outer header (including KEM ciphertext) is the inner PXAE keyContext:
append NUL and SHA-512 of the complete outer header to the AES-256-GCM
HKDF info. The 32-byte KEM shared secret is the HKDF input. The inner
algorithm is fixed; no legacy fallback. Application AAD remains separately
bound using the existing domain. Never substitute a generic hybrid KEM for
X-Wing: exact suite interoperability is required.

The native parser checks configured suite, outer budget, fixed header size,
inner AES-256-GCM algorithm and complete inner structure. It borrows bytes
without allocation. The writer size planner reserves the outer header
before planning inner PXAE. Earlier structural rejection than the current
binary reader is intentional for this internal module; public error
mapping and provider ordering must be reviewed before routing.

Existing WebCrypto CryptoKey objects, including non-extractable keys, must
remain usable without exporting private material. Keep KEM operations in
the adapter until a compatible native key/provider boundary exists.
Preserve cancellation and tracked asynchronous operations; wipe owned
shared secrets on success, failure and cancellation. Never treat successful
decapsulation alone as authentication; verify all inner AEAD tags and the
final frame. Preserve runtime capability checks until native support is
validated. Native KEM, HKDF, AEAD and streaming are not implemented here.

Five Rust tests cover all suite IDs and sizes, two historical packets
extracted from the existing compatibility fixture, truncation, mismatched
suites, inner algorithm, limits and structurally valid tampering. Synthetic
packets are not cryptographically valid. Tests, formatting and compilation
remain unexecuted. No production routing or dependency changes.
