# M05c — PXKM envelope migration

Reference: KmsEncryptionPlugin 2.1.0, src/plugin/kms_encryption.ts.
Node.js 24+; shared branch migration/pipex-v2.

PXKM wire version 1: magic (4), version (1), algorithm AES-256-GCM (1),
zero flags (2), encrypted key length (u32 BE), ciphertext length (u32 BE),
IV (12), encrypted key, ciphertext, tag (16). The fixed header is 28 bytes.
AAD is the complete fixed header plus encrypted key and optional 64-byte
associated-data binding. Legacy layout is key length, encrypted key, IV,
tag, ciphertext; explicit opt-in only, disallowed with associated data.
Malformed PXKM magic must never fall back to legacy.

The native structural parser borrows all fields and checks exact packet
length, key and output budgets before provider access. Encoded sizing checks
u32 wire limits. It performs no authentication or KMS operation.

Keep asynchronous caller-owned KMS callbacks, capability checks,
UTF-8 key identifier limits, cancellation/timeout, sanitized errors and
late-result key disposal in the TypeScript adapter until validated.
Do not retry provider calls implicitly. Preserve binary-only capability.
Future native encryption must use fresh secure random IVs, an exact 32-byte
data key, verified AES-GCM, and wipe owned secret and failed plaintext
buffers. No plaintext may be returned before authentication. Provider
errors must not leak key identifiers or secrets. Validate minimum output
budget before key generation and exact output size after generation.

Six Rust tests cover synthetic structural packets, truncation, trailing
data, malformed lengths and flags, legacy policy, budgets and the fact
that structural parsing does not authenticate tags. Real cryptographic
and provider interoperability tests, Rust compilation, formatting and
Clippy remain outstanding. No production routing changes.
