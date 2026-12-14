# PipeX

PipeX composes compression, authenticated encryption, and HMAC integrity checks into reversible data-processing pipelines for Node.js buffers, files, and streams.

[![npm version](https://img.shields.io/npm/v/@snyxex/pipex)](https://www.npmjs.com/package/@snyxex/pipex)
[![license](https://img.shields.io/github/license/Snyxex/PipeX)](https://github.com/Snyxex/PipeX/blob/main/LICENSE)
[![CI](https://img.shields.io/badge/CI-Jenkins-informational)](https://github.com/Snyxex/PipeX/commits/main/)
[![TypeScript](https://img.shields.io/badge/TypeScript-types-included-blue)](https://github.com/Snyxex/PipeX/blob/main/package.json)
[![npm package size](https://img.shields.io/npm/unpacked-size/@snyxex/pipex)](https://www.npmjs.com/package/@snyxex/pipex)

## Installation

```sh
npm install @snyxex/pipex
```

Requires **Node.js 22 or newer** and ESM. PipeX uses Node.js streams, cryptography, and filesystem facilities; it does not provide a browser build. 

## Quick Start

This in-memory example requires no native filesystem bindings.

```ts
import { DataEngine, CompressionPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(
  new CompressionPlugin({ type: 'gzip', level: 6 }),
);

const encoded = await engine.binary.run({ id: 42, status: 'ready' });
const original = await engine.binary.undo<{ id: number; status: string }>(encoded);

console.log(original); // { id: 42, status: 'ready' }
```

## Core Concepts

- **DataEngine:** Owns the configured plugin chain, resource limits, operation lifecycle, and binary/file/stream controllers.
- **Controllers:** `engine.binary` processes in-memory values, `engine.file` works with paths under an allowed root, and `engine.stream` connects Node.js streams.
- **Plugin:** Implements `process(Buffer, context)` and optionally `reverse` or `createStream`.
- **Transformation:** Plugins run in registration order. Reverse transformations execute reversible plugins in the opposite order.
- **Capabilities:** Query whether a plugin supports processing, reversal, or native/fallback streaming.
- **Execution context:** Request-scoped metadata, cancellation signal, limits, and optional logging/tracing.
- **Source and destination:** The input and output objects passed to the relevant controller; they are concepts, not exported PipeX classes.

`pack()` and `unpack()` are **serialization-only** operations; they do not apply the transformation pipeline.

## Transformation Examples

### Compression

```ts
import { DataEngine, CompressionPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(new CompressionPlugin({ type: 'brotli', level: 5 }));
const result = await engine.binary.run('Repeated application data');
console.log(await engine.binary.undo<string>(result));
```

Choose `gzip`, `brotli`, `zstd`, or `none`. Use `supportsZstdCompression()` before enabling Zstandard for a deployment. Zstandard requires Node.js 24.22+ on the 24 line or 26.10+ on the 26 line.

For data with shared patterns, supply a Zstandard `dictionary` as a Buffer of up to 1 MiB. Keep the dictionary version with application metadata and supply the matching bytes when decompressing.

### Encryption

```ts
import { randomBytes } from 'node:crypto';
import { DataEngine, EncryptionPlugin } from '@snyxex/pipex';

// Demonstration only: retain this key securely to decrypt persisted data.
const key = randomBytes(32);
const engine = new DataEngine().use(new EncryptionPlugin({
  algorithm: 'aes-256-gcm',
  key,
  allowLegacyDecrypt: false,
}));

const encrypted = await engine.binary.run('confidential');
const plaintext = await engine.binary.undo<string>(encrypted);
console.log(plaintext);
```

Alternative algorithm: `chacha20-poly1305`. Both require a 32-byte key.

### Hashing / HMAC integrity

```ts
import { DataEngine, HashingPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(new HashingPlugin({
  algorithm: 'sha256',
  secret: process.env.PIPEX_HMAC_SECRET ?? (() => { throw new Error('Missing HMAC key'); })(),
}));

const signed = await engine.binary.run('message');
const verified = await engine.binary.undo<string>(signed);
console.log(verified);
```

`HashingPlugin` **appends a keyed HMAC** and verifies it during reversal. It is not a standalone, one-way digest API. The secret must contain at least 16 characters; use a high-entropy secret in production.

### Combined reversible pipeline

```ts
import { randomBytes } from 'node:crypto';
import { DataEngine, CompressionPlugin, EncryptionPlugin, HashingPlugin } from '@snyxex/pipex';

const encryptionKey = randomBytes(32);
const hmacSecret = randomBytes(32).toString('hex');
const engine = new DataEngine()
  .use(new CompressionPlugin({ type: 'gzip', level: 6 }))
  .use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: encryptionKey }))
  .use(new HashingPlugin({ algorithm: 'sha512', secret: hmacSecret }));

const result = await engine.binary.run({ event: 'example' });
const restored = await engine.binary.undo<{ event: string }>(result);
console.log(restored);
```

Keep keys outside code and configuration repositories. The HMAC in this example is an optional additional integrity layer; authenticated encryption already authenticates encrypted data.

## Data Interfaces

| Controller | Use | Runtime considerations |
| --- | --- | --- |
| `engine.binary` | Values and buffers held in memory | Does not load native file bindings |
| `engine.file` | Files on disk | Uses Koffi-based native filesystem operations |
| `engine.stream` | Large streams, pipes, sockets | Uses Node.js backpressure and supports `AbortSignal` |

### Binary

```ts
const encoded = await engine.binary.run({ ok: true });
const decoded = await engine.binary.undo(encoded);
const serialized = engine.binary.pack({ ok: true });
const parsed = engine.binary.unpack<{ ok: boolean }>(serialized);
```

For data reconstructed after transport or storage, supply a trusted `expectedType` to `undo`; never trust unverified type metadata.

### Files

```ts
await engine.file.process('./data/source.bin', './data/source.px', './data');
await engine.file.reverse('./data/source.px', './data/restored.bin', './data');
```

Output is staged and atomically replaced. Paths are restricted to `allowedRoot`; create the parent directories first.

Use `await engine.file.verify(inputPath, allowedRoot)` to authenticate an encrypted file through the complete reverse pipeline and discard the recovered bytes. File operations accept an optional `onProgress` callback with bytes read, elapsed time, and the fraction read when the input size is known. Await the operation to confirm success.

The `pipex` command accepts a trusted JavaScript module that exports a configured `source` engine. Re-encryption and migration also use a `destination` engine. For batch migration, export `entries` as an array of `{ input, output }` objects. Paths are relative to the working directory unless absolute.

```sh
pipex verify --config ./pipex.mjs --root ./data ./data/archive.px
pipex reencrypt --config ./pipex.mjs --root ./data ./data/archive.px ./data/upgraded.px
pipex migrate --config ./pipex.mjs --root ./data --dry-run
```

Run `pipex migrate` with the same configuration to execute the plan. The dry run authenticates each input, checks target paths, and checks both pipeline configurations. Each command reports JSON on stdout and exits nonzero on failure. Submit pending entries again to resume. Successful outputs are committed individually. The same batch operation is available to applications as `migrateFiles(source, destination, entries, allowedRoot, { dryRun })`.

`signFile(input, privateKey, allowedRoot)` and `verifyFileSignature(input, signature, publicKey, allowedRoot)` accept ML-DSA or SLH-DSA key objects for post-quantum signatures. The key type selects the algorithm. The existing RSA key path reads and writes RSA-PSS signatures. Store the signature alongside the file and obtain the public key from a trusted source. See [file signatures](docs/security/threat-model.md#file-signatures) for the signed bytes and runtime requirements.

Use `sourceEngine.file.reencrypt(input, output, destinationEngine, allowedRoot, { signal })` to migrate an encrypted file to a new key or suite. Configure the source engine for decryption and the destination engine for encryption. PipeX streams decrypted bytes between the pipelines in memory and commits the new encrypted file when both finish. Use distinct source and destination paths. See the [rolling upgrade guide](docs/security/encryption-migration.md#rolling-out-post-quantum-encryption).

### Streams

```ts
import { createReadStream, createWriteStream } from 'node:fs';

const controller = new AbortController();
await engine.stream.pipe(
  createReadStream('./source.bin'),
  createWriteStream('./output.px'),
  false,
  { signal: controller.signal, timeoutMs: 30_000 },
);
```

The `reverse` argument is `true` when decoding. Serialization-only stream adapters are `engine.stream.pack()` and `engine.stream.unpack()`.

## Plugins

### Built-in plugins

| Plugin | Purpose | Notes |
| --- | --- | --- |
| `CompressionPlugin` | Gzip, Brotli, and Zstandard | Reversible with native streaming |
| `EncryptionPlugin` | AES-256-GCM / ChaCha20-Poly1305 | Reversible authenticated frames |
| `PostQuantumEncryptionPlugin` | ML-KEM-512, ML-KEM-768, ML-KEM-1024, or hybrid X-Wing with AES-256-GCM | Binary, stream, and file operations using Node's WebCrypto KEM support |
| `HashingPlugin` | HMAC-SHA-256 / HMAC-SHA-512 | Appends and verifies a keyed digest |
| `BenchmarkPlugin` | Processing metrics | Observes transformation timings |
| `ValidationPlugin` | Application schema validation | Integrates Zod |
| `WorkerPoolPlugin` | Caller-supplied worker module transforms | Opt-in local Piscina pool |
| `KmsEncryptionPlugin` | Envelope encryption using caller-supplied KMS | Binary-only; needs KMS provider |

The `Plugins` object exposes these constructors under their shortened names, e.g. `Plugins.Compression`.

### Post-quantum encryption

Select `ML-KEM-512`, `ML-KEM-768`, or `ML-KEM-1024` for post-quantum key encapsulation (Node.js 24.7+) or `MLKEM768-X25519` for the hybrid X-Wing suite (Node.js 24.22+ on the 24 line or 26.10+ on the 26 line). The runtime must provide the selected WebCrypto KEM. This example generates an in-memory recipient key pair. Use your application's trusted key distribution and storage for persistent data.

```ts
import { webcrypto } from 'node:crypto';
import { DataEngine, PostQuantumEncryptionPlugin } from '@snyxex/pipex';

const algorithm = 'MLKEM768-X25519';
const { publicKey, privateKey } = await webcrypto.subtle.generateKey(
  algorithm, false, ['encapsulateBits', 'decapsulateBits'],
);
const sender = new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, publicKey }));
const recipient = new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, privateKey }));

const encrypted = await sender.binary.run(Buffer.from('confidential'));
const restored = await recipient.binary.undo(encrypted, { expectedType: 'buffer' });
```

The same plugin supports `stream.pipe()`, `file.process()`, and `file.reverse()`. See the [security model](docs/security/threat-model.md#recipient-key-encryption) for key handling, compatibility, and stream finalization.

For a mixed deployment, keep using the existing encryption plugin for recipients on older PipeX versions and enable the new plugin for recipients provisioned for the selected KEM suite. See the [rolling upgrade guide](docs/security/encryption-migration.md#rolling-out-post-quantum-encryption).

Classic, recipient-key, and KMS encryption accept optional `associatedData`, such as a trusted tenant or record identifier encoded with `Buffer.from(id, 'utf8')`. Configure the same bytes for encryption and decryption. See [associated data](docs/security/threat-model.md#associated-data).

Use `supportsPostQuantumEncryption(algorithm)` to check the selected mode at startup. Use `inspectEncryptionEnvelope(data)` to identify a recognized header for diagnostics. Configure the recipient's mode and key through your application's trusted configuration.

### Require post-quantum protection

Set `requirePostQuantum: true` on a `DataEngine` to require a post-quantum envelope for binary, stream, and file transformations. Use the same option separately on file-signature calls to require ML-DSA or SLH-DSA. For Node TLS, `postQuantumTlsOptions({ requirePostQuantumAuthentication: true })` requires hybrid key exchange and ML-DSA handshake signatures. The [security guide](docs/security/threat-model.md#requiring-post-quantum-protection) shows how to configure each layer.

Run the [rolling upgrade and key rotation example](examples/encryption-rollout.mjs) from the built checkout with `npm run test:examples`.

### Plugin lifecycle

Register with `engine.use(plugin)` in the intended order, or use `DataEngine.fromConfig()` with registered plugin names. Third-party plugins may implement `ProcessorPlugin` or extend `BasePlugin`. Registration validates capability declarations; pipeline configuration cannot change during an active operation. Reverse operations reject pipelines containing non-reversible plugins rather than silently skipping a step.

Check a configured chain before reading a file or opening a stream with `engine.preflight({ target: 'file', reverse: true, requireNativeStreaming: true })`. The result contains `ok` and structured `issues` for unsupported capabilities or a global object schema.

Read [the full API reference](docs/api/reference.md) for the plugin contract, constructor options, and error types.

## Streaming & Backpressure

`stream.pipe(source, destination, reverse?, options?)` connects a source to the configured transform chain and destination, awaiting completion. Node.js backpressure propagates across native stream plugins. `stream.into(destination)` and `stream.reverseInto(destination)` expose writable adapters for use with Node.js pipelines.

Plugins lacking `createStream()` use a per-chunk fallback **only when chunk independence is valid**. Such a fallback is not suitable for algorithms requiring whole-message authentication or global framing.

Authenticated encryption emits bounded frames, each verified before its plaintext is released. Previously authenticated frames can already have been consumed if a later frame or final marker fails: **treat successful stream completion as the transaction commit point**. HMAC verification, unlike per-frame AEAD, withholds complete bounded plaintext until its final digest verifies.

Cancellation uses `AbortSignal`; operation limits and deadlines apply to stream processing.

### Lifecycle, cancellation, and cleanup

PipeX runs byte-stream transformations through Node.js `stream/promises.pipeline()`. This awaits completion, propagates failures from the source, any plugin transform, or the destination, and destroys connected streams when a stage fails or the operation is aborted.

```ts
import { createReadStream, createWriteStream } from 'node:fs';
import { DataEngine, CompressionPlugin } from '@snyxex/pipex';

const controller = new AbortController();
const engine = new DataEngine().use(new CompressionPlugin({ type: 'gzip' }));

await engine.stream.pipe(
  createReadStream('./input.bin'),
  createWriteStream('./output.px'),
  false,
  { signal: controller.signal, timeoutMs: 30_000 },
);

// controller.abort() cancels an operation in progress.
```

For a destination you already own, `stream.into(destination, options)` and `stream.reverseInto(destination, options)` expose a writable endpoint. Connect external sources using `pipeline()`, **not** unguarded `.pipe()`:

```ts
import { pipeline } from 'node:stream/promises';

await pipeline(
  createReadStream('./input.bin'),
  engine.stream.into(createWriteStream('./output.px'), { signal: controller.signal }),
  { signal: controller.signal },
);
```

Backpressure propagates through the transforms: a slow downstream writable pauses upstream reads instead of buffering the entire input. Memory still depends on configured frame limits and plugin implementations; `binary.run()` is deliberately in-memory, and HMAC verification may hold a bounded complete message until its digest is verified.

**Lifecycle rules:** Each invocation requires fresh source and destination stream instances; the same `DataEngine` may process multiple operations. On abort or failure, the source, plugin streams, and destination are destroyed. A failed destination can contain partial output: use the file controller's atomic-output operations when partial files must not become visible. Set `timeoutMs` and resource limits appropriate for large inputs. A caller-owned `AbortSignal` is supported by binary, stream, and file controllers; aborted operations reject rather than producing partial success.

## API Reference

See **[docs/api/reference.md](docs/api/reference.md)** for public entry points, signatures, options, return values, error classes, and serialization semantics.

Primary operations:

```ts
new DataEngine(limits?)
DataEngine.fromConfig(config)
engine.use(plugin)
engine.binary.run(input, options?)
engine.binary.undo(result, options?)
engine.binary.pack(data)
engine.binary.unpack(buffer)
engine.file.process(inputPath, outputPath, allowedRoot?, options?)
engine.file.reverse(inputPath, outputPath, allowedRoot?, options?)
engine.stream.pipe(source, destination, reverse?, options?)
```

## Security

**Hashing is not encryption.** HMAC detects unauthorized modification when its key remains secret; it does not conceal contents. Authenticated encryption provides confidentiality and integrity. Complete-message integrity for framed encrypted streams is confirmed only after the final authenticated frame and successful completion.

- **Encryption:** AES-256-GCM and ChaCha20-Poly1305 with 32-byte keys; authenticated framing uses the `PXAE` v4 format.
- **Authentication tags:** A frame is not emitted as plaintext until its AEAD tag verifies. Sequence numbers and a final authenticated frame detect reordering, duplication, and truncation.
- **Key handling:** Supply keys through a secret manager or application-managed KMS. PipeX is not a key vault. Do not reuse a randomly generated per-process key for data requiring later decryption.
- **HMAC:** SHA-256 or SHA-512 with a caller-owned secret. A mismatched or truncated digest rejects reversal.
- **Limits:** Input, output, frame, concurrency, and timeout limits protect the host; configure them for the deployment.
- **KMS:** External providers are supplied by the application; the KMS plugin is binary-only and requires a working `generateDataKey` capability.

**Compatibility:** Version 4 encryption writes framed `PXAE` only. Set `allowLegacyDecrypt: true` to read unversioned v3 data during migration, and set it to `false` after migration. If omitted, the binary API rejects v3 and the stream and file APIs retain their historical v3 reader. Keep the original plugin configuration and secrets for data you need to restore.

See [Encryption migration](docs/security/encryption-migration.md) and [Production security](docs/guides/production.md).

## Error Handling

Operations reject on invalid configuration, unsupported reverse/stream operations, resource-limit violations, authentication failures, aborted operations, timeouts, and underlying stream/filesystem errors. Typed errors include `PipeXError`, `UnsupportedReverseError`, `UnsupportedStreamingError`, `OperationAbortedError`, `OperationTimeoutError`, and worker/KMS errors. Check `error.code` on `PipeXError` when branching on supported classifications; other errors may be ordinary `Error` instances.

```ts
import { OperationTimeoutError } from '@snyxex/pipex';

try {
  await engine.binary.run('data', { timeoutMs: 1000 });
} catch (error) {
  if (error instanceof OperationTimeoutError) {
    console.error('Transformation timed out');
  } else {
    throw error;
  }
}
```

## Optional Features

- **Worker Threads:** `WorkerPoolPlugin` is opt-in at runtime, but `piscina` is presently installed as a regular dependency. Workers execute caller-provided module exports, not a built-in job scheduler.
- **Native file operations:** `engine.file` uses `koffi`, currently a regular dependency. Binary and stream controllers do not load these native bindings. File operations fail if required native bindings are unavailable; there is no path-only fallback.
- **KMS:** `KmsEncryptionPlugin` requires a provider implementation supplied by your application.
- **Validation and observability:** Zod validation, logging, tracing, audit logging, and caller-owned failure sinks are integrated only when configured.

## Performance & Resource Limits

Streaming reduces whole-payload buffering, but some operations (including HMAC verification and binary processing) necessarily retain bounded data in memory. The engine enforces finite defaults for input/output bytes, frames, concurrent operations, retry attempts, and deadlines.

```ts
const limited = new DataEngine({
  maxInputBytes: 64 * 1024 * 1024,
  maxOutputBytes: 256 * 1024 * 1024,
  maxFrameBytes: 8 * 1024 * 1024,
  maxConcurrentOperations: 32,
  operationTimeoutMs: 30_000,
});
```

These are example limits, not all defaults. See [resource-limit details](docs/guides/production.md#resource-limits).

## Documentation

- [Documentation index](docs/README.md)

- [Complete public API reference](docs/api/reference.md)
- [Architecture](docs/architecture/overview.md)
- [Production operations and security](docs/guides/production.md)
- [Encryption v4 migration](docs/security/encryption-migration.md)
- [Changelog](CHANGELOG.md)

## Contributing & License

See [CONTRIBUTING.md](CONTRIBUTING.md), [SUPPORT.md](SUPPORT.md), and [SECURITY.md](SECURITY.md). Report vulnerabilities privately according to the security policy, not in public issues.

MIT © Snyxex.
