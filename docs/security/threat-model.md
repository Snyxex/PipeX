# Encryption security and threat model

This document covers the cryptographic boundary of `@snyxex/pipex`. It is not an independent security audit or a certification.

## Supported algorithms and formats

| Component | Algorithm | Authentication |
| --- | --- | --- |
| `EncryptionPlugin` | AES-256-GCM | 16-byte AEAD tag for each framed record and an authenticated final frame |
| `EncryptionPlugin` | ChaCha20-Poly1305 | 16-byte AEAD tag for each framed record and an authenticated final frame |
| `PostQuantumEncryptionPlugin` | ML-KEM-512, ML-KEM-768, ML-KEM-1024, or X-Wing with framed AES-256-GCM | Envelope and frame authentication with the recipient's encapsulated key |
| `KmsEncryptionPlugin` | AES-256-GCM envelope encryption | 16-byte AEAD tag, using the KMS provider's generated data key |
| `HashingPlugin` | HMAC-SHA-256 and HMAC-SHA-512 | Keyed integrity, **not confidentiality** |

All cryptographic operations use Node.js `node:crypto`. PipeX does not implement its own cipher primitives.

## Keys, salts, nonces and tags

`EncryptionPlugin` requires a caller-supplied **32-byte Buffer key**. There is no fallback key or embedded secret. Keep keys in a secret manager; use distinct keys by environment and encryption domain. Do not log, commit, or derive production keys from hard-coded strings. The library does not store or rotate your keys.

The current PXAE framed writer generates a 16-byte random salt with Node.js `randomBytes()`, derives a fresh per-message encryption key with HKDF-SHA-256, and constructs a 12-byte nonce from the unique frame sequence within that message. The salt/header and frame metadata are authenticated as associated data (AAD). Frame tags are 16 bytes; `decipher.final()` must succeed before the frame plaintext is released. The authenticated final frame detects truncation; reordered, duplicated and malformed frame sequences are rejected. Never assume complete-message success until the stream finishes without error.

Set `allowLegacyDecrypt: false` to require framed data across binary, stream, and file operations. Use `true` for controlled migrations. If omitted, binary rejects unversioned v3 and stream and file retain their historical v3 reader for existing customers. Legacy decryption may buffer an entire input up to configured byte limits. The writer always emits `PXAE`.

The KMS plugin obtains a plaintext/wrapped data key from the caller's KMS provider, generates a fresh 12-byte random IV via `randomBytes()`, and attempts to zero plaintext data-key buffers after use. KMS provider security, IAM policy, key rotation, and availability are the application operator's responsibility.

## Recipient-key encryption

The recipient encryption plugin uses one of the three [ML-KEM parameter sets (FIPS 203)](https://csrc.nist.gov/pubs/fips/203/final) or the [X-Wing hybrid suite](https://datatracker.ietf.org/doc/draft-connolly-cfrg-xwing-kem/), exposed by Node.js as `MLKEM768-X25519`. These WebCrypto APIs are [under active development in Node.js](https://nodejs.org/download/release/v24.22.2/docs/api/webcrypto.html#modern-algorithms-in-the-web-cryptography-api).

Each message gets a fresh KEM shared secret. The `PXKQ` v1 prefix contains the four-byte magic, one-byte version, one-byte suite ID, and the fixed-length KEM ciphertext. The suite IDs are 1 for ML-KEM-768 (1,088 bytes), 2 for X-Wing (1,120 bytes), 3 for ML-KEM-512 (768 bytes), and 4 for ML-KEM-1024 (1,568 bytes). AES-256-GCM frames follow the prefix. Their HKDF context includes a SHA-512 digest of the complete prefix. Readers require the configured version and suite before they decapsulate, and they require the authenticated final frame. Existing PXAE and KMS records keep their own readers.

Verify the recipient's public key through a trusted channel. Anyone with that public key can encrypt a message to the recipient. The application supplies sender authentication, key selection and rotation, and replay protection. Use separate recipient keys for the two suites. Treat plaintext from streaming reads as incomplete until final authentication succeeds.

## File signatures

Use Node.js 24.8 or newer with native support for the selected key type. The detached signing API accepts ML-DSA-44, ML-DSA-65, ML-DSA-87, and the native SLH-DSA SHA2 and SHAKE parameter sets. The asymmetric key type selects the signing and verification algorithm.

For ML-DSA and SLH-DSA, PipeX streams the exact file bytes through SHA-512 and signs the 64-byte digest using the native signature API with the UTF-8 context `PipeX detached file signature v1 SHA-512`. The output is the raw detached signature. Use the same digest and context when verifying outside PipeX. Store the key identity with trusted application metadata. RSA key objects retain the original RSA-PSS/SHA-256 behavior.

## Requiring post-quantum protection

Set `requirePostQuantum: true` in `DataEngine.fromConfig()` or in the second argument to `new DataEngine(limits, securityOptions)`. Place the built-in post-quantum plugin last in the forward pipeline so the result uses the authenticated PXKQ envelope. The policy rejects classic encryption plugins and the existing KMS plugin, serialization-only calls, and failure sinks that could receive plaintext. Normal limits, cancellation, and trusted plugin configuration still apply. Use a separately configured legacy reader to migrate saved data to a required-PQ destination engine.

```ts
import { DataEngine, PostQuantumEncryptionPlugin } from '@snyxex/pipex';

const algorithm = 'ML-KEM-768';
const sender = new DataEngine({}, { requirePostQuantum: true })
  .use(new PostQuantumEncryptionPlugin({ algorithm, publicKey }));
const recipient = new DataEngine({}, { requirePostQuantum: true })
  .use(new PostQuantumEncryptionPlugin({ algorithm, privateKey }));

const packet = await sender.binary.run(Buffer.from('confidential'));
const restored = await recipient.binary.undo(packet, { expectedType: 'buffer' });
```

In this example, `publicKey` and `privateKey` are the provisioned recipient's WebCrypto keys. Each endpoint receives only the key it needs. Choose `MLKEM768-X25519` on both endpoints for hybrid encapsulation.

Pass `{ requirePostQuantum: true, signal }` as the last argument to `signFile()` and `verifyFileSignature()` to require an ML-DSA or SLH-DSA key. Choose the expected key through trusted configuration.

```ts
import { signFile, verifyFileSignature } from '@snyxex/pipex';

const policy = { requirePostQuantum: true };
const signature = await signFile(inputPath, signingKey, allowedRoot, policy);
const valid = await verifyFileSignature(inputPath, signature, verificationKey, allowedRoot, policy);
```

### Transport

Apply transport policy in the TLS, QUIC, or SSH implementation at every connection boundary, including proxy-to-origin links. For hybrid TLS 1.3, select a permitted group from [RFC 10024](https://www.rfc-editor.org/info/rfc10024/) and configure both endpoints to reject connections that cannot negotiate an approved group. Test against a compatible peer and a classical-only peer. Check certificate and peer authentication requirements separately from key establishment. PipeX stream operations apply the payload policy to bytes regardless of the connection carrying them.

For Node TLS, spread `postQuantumTlsOptions()` last into the options passed to `tls.createServer()` and `tls.connect()`. It requires TLS 1.3 and the hybrid `X25519MLKEM768` group, and throws during setup if the runtime cannot configure that group. Set `requirePostQuantumAuthentication: true` in the helper to require ML-DSA handshake signatures. Supply a compatible certificate and private key on endpoints that authenticate with a certificate. Use hostname verification and a trust store appropriate for your certificate chain. For mutual TLS, configure server-side `requestCert: true` and `rejectUnauthorized: true` and install the client trust anchors. A policy for certificate chain signatures, plus non-Node termination points, QUIC, and SSH, needs separate configuration.

```ts
import { connect, createServer } from 'node:tls';
import { postQuantumTlsOptions } from '@snyxex/pipex';

const policy = postQuantumTlsOptions({ requirePostQuantumAuthentication: true });
const server = createServer({ cert: serverCertificate, key: serverKey, ...policy }, handleConnection);
const client = connect({ host, port, servername: host, ca: trustedCertificates, ...policy });
```

The policy applies where the connection terminates. Configure the same requirements on a proxy and its origin connection if both hops must meet them.

## Associated data

`EncryptionPlugin`, `PostQuantumEncryptionPlugin`, and `KmsEncryptionPlugin` accept an optional `associatedData` byte array up to 64 KiB. Use it to bind encrypted data to application-owned context such as a tenant or record ID. Derive those bytes from trusted context on both sides and use a consistent encoding. The plugin binds a domain-separated digest at construction and the encrypted packet carries no copy of the metadata. For record-specific context, configure the plugin with the expected record's bytes.

The reader must supply exactly the bytes used by the writer for authentication to succeed. Omit the option for packets originally written without it. With associated data configured, unversioned legacy packets are rejected even when legacy decryption is enabled.

## Failure behavior

- Invalid/missing keys throw `InvalidKeyError`.
- AEAD tag verification failures throw `AuthenticationError`; no decrypted plaintext is returned for the failing frame.
- Unsupported algorithms and invalid encryption settings throw `EncryptionError`.
- Malformed/truncated headers or frames, limit violations, and cancelled operations reject. Not every parse error is an `AuthenticationError`; validate by error classification rather than exposing internal distinctions to untrusted clients.
- Errors should not include secret key material or ciphertext. Avoid logging raw exceptions from external KMS clients or private payloads.

## Plugin trust boundaries and isolation

- **In-process plugins are trusted code:** Any plugin registered with `engine.use(...)` executes inside the application's Node.js process and shares memory, `node:crypto` access, and caller-supplied keys/plaintexts. Never load untrusted or third-party plugins into an in-process `DataEngine` that holds production keys or sensitive payloads.
- **Untrusted or isolated execution:** For untrusted transformations, run them out-of-process in an OS-isolated worker/container with minimal filesystem/network privileges, or use `WorkerPool` (`@snyxex/pipex/parallel`) without passing master keys into the worker environment.
- **Serialization boundaries:** Validation and MessagePack decoding enforce frame/depth/type limits before user schema callbacks run, but they do not sandbox arbitrary JavaScript code inside custom plugins.

## KMS and key lifecycle responsibilities

- **Key separation:** Use distinct master keys and KMS key IDs per environment (dev/staging/prod), tenant, and purpose (payload encryption vs. HMAC vs. detached file signing). Bind tenant/record context via `associatedData`.
- **Key rotation:** Rotate master keys and recipient keys according to organizational policy (e.g., NIST SP 800-57). Keep previous decryption keys or KMS key versions available only as long as needed to migrate/re-encrypt stored records (`reencryptFile()` / `EncryptionPlugin` key ring), then retire them.
- **KMS provider contract:** `KmsEncryptionPlugin` enforces central timeouts/cancellation and zeroes plaintext data-key buffers best-effort after use (including late-resolving provider responses after abort). Provider authentication, IAM least privilege, audit logging, and key-wrapping availability remain the caller/operator's responsibility.

## Memory, key lifetimes, and runtime limitations

- **Best-effort zeroing:** PipeX zeroes internal temporary cryptographic buffers (`derivedKey`, `nonce`, `aad`, `frameBodyBuffer`, `pending`, KMS plaintext data keys, PQ shared-secret buffers, and partial `output` buffers on encryption failure) via `.fill(0)` on completion, error, or abort.
- **Caller-owned buffers:** Master keys passed to `EncryptionPlugin` and input/output `Buffer` values returned to the caller remain live until the caller zeroes or releases them.
- **JavaScript / V8 runtime limits:** Node.js/V8 garbage collection may relocate or copy `Buffer`/`TypedArray` backing stores, and small pooled allocations or core/heap dumps can retain key or plaintext fragments. Disable core dumps in production (`ulimit -c 0`), restrict heap-snapshot signals, and never log raw buffers or `KmsEncryptionPlugin` provider errors.

## Cryptographic standardization vs. FIPS 140-3

PipeX relies on standardized algorithms implemented by Node.js `node:crypto` / OpenSSL: AES-256-GCM (NIST SP 800-38D), HKDF-SHA-256 (RFC 5869), HMAC-SHA-256/512 (FIPS 198-1), ML-KEM (FIPS 203), ML-DSA (FIPS 204), and SLH-DSA (FIPS 205). Using standardized algorithms does **not** by itself constitute FIPS 140-3 cryptographic module validation; environments requiring FIPS 140-3 must explicitly configure and verify a FIPS-validated Node.js/OpenSSL provider at the host runtime level.

## BSI TR-02102 alignment notes

- **Disable legacy v3 decryption:** Always pass `allowLegacyDecrypt: false` explicitly to `EncryptionPlugin` for `stream` and `file` operations in production; the implicit `undefined` fallback on `stream`/`file` is retained solely for backwards-compatible migrations.
- **Post-quantum parameter selection:** For long-term confidentiality or BSI TR-02102-1 alignment, choose `ML-KEM-768`, `ML-KEM-1024`, or hybrid `MLKEM768-X25519` rather than `ML-KEM-512`, and `ML-DSA-65`/`ML-DSA-87` rather than `ML-DSA-44` for detached file signatures.
- **Operational hygiene:** Pair payload encryption with TLS 1.3 (`postQuantumTlsOptions()`), strict host/process isolation, and verified encrypted backups.

## Release integrity and SBOM

Release candidates (`Jenkinsfile.release-check`) and isolated npm stage publications (`Jenkinsfile.npm-publish`) enforce mandatory gates: pinned `main` commit verification, `scripts/release-preflight.mjs --online`, full-history `gitleaks` scanning, `npm run quality:ci`, `npm audit --audit-level=high`, clean consumer tarball verification (`scripts/verify-packed-consumer.mjs`), SHA-256 checksums (`.artifacts/sha256.txt`), and CycloneDX SBOM generation (`.artifacts/sbom.cdx.json`). Self-hosted Jenkins does not emit npm OIDC `--provenance` attestations (which require GitHub Actions or GitLab CI OIDC); npm 2FA approval remains mandatory before public release.

## Threat model

The protected assets are the confidentiality and integrity of transformed data and application-held encryption keys. The attacker may control or tamper with stored ciphertext, frames, network transport, or metadata; they are **not** assumed to know the 32-byte key or to execute arbitrary code inside the application process.

Within that model, AEAD authenticates encrypted frames and finalization. It does **not** prevent replay of an entire previously valid encrypted message, protect a compromised host or key, authenticate the business identity of a sender, provide authorization, or guarantee tenant isolation. The application must implement replay controls, identity checks, secure endpoints, and protected key storage.

## Known limitations

- Streaming output can expose earlier **individually authenticated frames** before a later frame or the final marker fails. Stage sensitive outputs until the full stream completes if atomicity is required.
- The binary API is in-memory. Streaming reduces buffer pressure, but maximum frame sizes and legacy payload paths still determine memory needs.
- A legacy migration option intentionally accepts an older wire format and should remain disabled by default.
- `KmsEncryptionPlugin` supports binary operations only; its provider is supplied by the application.
- `HashingPlugin` provides keyed HMAC verification, not encryption or password hashing.
- Secrets passed as `Buffer` remain subject to Node.js/V8 memory management; wiping some temporary buffers does not guarantee erasure of every memory copy.
- Nonce uniqueness depends on never reusing the same per-message derived key/nonce sequence; use independent random salts and well-managed master keys. Rotate keys and monitor message volumes according to your environment's cryptographic policy.

## Reporting

Follow the private disclosure instructions in [../SECURITY.md](../../SECURITY.md). Never include production keys, customer data, or exploitable details in a public issue.
