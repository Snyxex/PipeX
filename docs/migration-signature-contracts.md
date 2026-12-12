# M05e — Detached file signature compatibility

Reference: src/core/fileSignatures.ts. The public API returns raw detached
signature bytes, not a PipeX envelope. Verification selects the algorithm
from the trusted public key, not from signature metadata.

RSA keys (Node type rsa only) use RSA-PSS with SHA-256 over file contents,
MGF1 SHA-256 and a digest-length salt (32 bytes). Do not double hash when
using a prehash API. Preserve rejection of Node rsa-pss key type unless
a separate compatibility change is approved.

ML-DSA-44/65/87 and all twelve SLH-DSA SHA2/SHAKE 128/192/256 f/s variants
use SHA-512 over file contents, then the ordinary signature operation
over that 64-byte digest with exact context bytes
"PipeX detached file signature v1 SHA-512".
This is the existing application-level prehash construction; do not
substitute standardized HashML-DSA or HashSLH-DSA prehash modes.

Signing requires a private key, verification a public key.
requirePostQuantum rejects RSA for both operations. Preserve boolean
validation and AbortSignal overload in the SDK. No silent downgrade.
Preserve existing raw signatures and false vs error behavior.

Keep trusted Node KeyObject ownership and secure openFileSource behavior
in the adapter until native equivalents are reviewed. Do not export
opaque private keys as a migration prerequisite. Preserve streaming
file hashing, allowed-root enforcement, cancellation, disposal and
the verification signature snapshot before asynchronous work.
No arbitrary new file/signature size caps are introduced in this unit.

Native signature_policy implements only the exact algorithm allowlist,
roles, digest selection, context and RSA-PSS salt policy. It neither
hashes nor signs nor verifies. Tests cover 15 PQ variants plus RSA,
both roles and downgrade rejection. Compile, formatting, actual
cryptographic interoperability and secure file I/O remain outstanding.
Next: reviewed crypto providers and historical cross-runtime signatures
for every supported algorithm; no production routing before validation.
Development remains on migration/pipex-v2, PR #50, Node >=24.
