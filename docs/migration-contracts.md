# M02 compatibility evidence

Reference revision `0befb4bb20b2b5e684fadee91cdfd5d661a52578`. From a built checkout run
`node --test test/integration/migration-contract.test.mjs`. The integration phase
of `npm run quality:ci` runs the same test. The JSON fixtures pin the named runtime
exports for both module systems, synthetic MessagePack bytes and a two-step binary
round trip. Event assertions retain names and ordering. The historical encryption
vectors remain in `test/fixtures/encryption-compatibility.json`.

## Controller and package contracts

Paths in the evidence column are relative to `test/` unless otherwise indicated.

| Documented path | TS evidence or open acceptance |
| --- | --- |
| Root, compression, encryption, hashing, validation, parallel, native, plugins/kms | `integration/migration-contract.test.mjs` compares every named export for ESM and CJS. `scripts/verify-dual-package.mjs` exercises all eight paths in a packed consumer and compiles representative ESM/CJS declarations. Full declaration snapshots for each subpath are open. |
| CLI help and invalid invocation, verify, reencrypt, migrate | New integration test checks output streams and status. `integration/file-tools.test.mjs` exercises verify and migrate. Successful CLI reencrypt is open. |
| DataEngine constructor, registerPlugin, fromConfig, use, pipeline, plugins, pluginCapabilities, limits, setLimits, preflight | `unit/core.test.mjs`, `unit/plugin-capabilities.test.mjs`, `security/resource-limits.test.mjs`, new FIFO trace. |
| binary.run, undo (result and raw), pack, unpack, packWithManifest, unpackWithManifest | New trace and bytes, `unit/core.test.mjs`, `security/audit-binary.test.mjs`, `security/audit-parser.test.mjs`. |
| stream.pipe, into, reverseInto, pack, unpack | `integration/stream-lifecycle.test.mjs`, `integration/streams-files.test.mjs`, new split-input identity vector. |
| file.process, reverse, pack, unpack, verify, reencrypt, progress | `integration/streams-files.test.mjs`, `security/audit-files.test.mjs`, `integration/file-verification.test.mjs`, `integration/file-reencryption.test.mjs`. |
| setDlq, setLogger, setTracer, setAuditLogger, setSchemaRegistry, loadSchema, setSchema, validate | `unit/core.test.mjs`, `unit/resilience.test.mjs`, `security/audit-observers.test.mjs`. |
| createOperationSignal, emitAudit, startRequest, trackWork, releaseRequest, endRequest, emitProgress, emitError | Controller-level evidence in `unit/resilience.test.mjs` and `security/audit-observers.test.mjs`. Direct standalone call sequences are open. |
| start, plugin:after, error, end, progress, manifest | New test fixes ordered success and failure events for binary operations. `integration/stream-lifecycle.test.mjs` and `security/audit-observers.test.mjs` exercise observers. Complete per-controller progress/manifest interleavings are open. |
| Plugin process, reverse, createStream, retryOptions, capabilities, WorkerPoolPlugin.close | `unit/plugin-capabilities.test.mjs`, `unit/resilience.test.mjs`, `integration/worker.test.mjs`. |
| KmsProvider capabilities and envelope, encryption option profiles and historical formats | `unit/kms.test.mjs`, `security/encryption-format.test.mjs`, `security/encryption-associated-data.test.mjs`, `security/post-quantum-encryption.test.mjs`. |
| TypedPipeline.pipe/run, type-only options, results, contexts and provider interfaces | `types/typed-pipeline.test.ts`, `unit/typed-pipeline.test.mjs`, `consumer/fixtures/consumer.ts`. Individual declaration equivalence outside these compiled examples is open. |

## Root symbol index

The table identifies existing suites that use each name directly. A suite can
exercise a symbol through another public path. Standalone behavioral parity is open for
entries with only the export-name check. All entries also have the runtime name check.

| Root export | Existing test reference |
| --- | --- |
| `AuthenticationError` | `security/encryption-hardening.test.mjs` |
| `BasePlugin` | `integration/stream-lifecycle.test.mjs`, `security/hardening.test.mjs` |
| `BenchmarkPlugin` | `unit/plugins.test.mjs` |
| `CompressionError` | `security/hardening.test.mjs`, `security/resource-limits.test.mjs` |
| `CompressionPlugin` | `integration/stream-lifecycle.test.mjs`, `integration/streams-files.test.mjs` |
| `DEFAULT_HIGH_WATER` | Export name checked. Standalone behavior open. |
| `DEFAULT_LIMITS` | `unit/kms.test.mjs` |
| `DataEngine` | `integration/file-reencryption.test.mjs`, `integration/file-tools.test.mjs` |
| `EncryptionError` | `unit/typed-errors.test.mjs` |
| `EncryptionPlugin` | `integration/file-reencryption.test.mjs`, `integration/file-tools.test.mjs` |
| `GuardedUnpackrStream` | Export name checked. Standalone behavior open. |
| `HashingError` | `security/resource-limits.test.mjs`, `unit/plugins.test.mjs` |
| `HashingPlugin` | `integration/worker.test.mjs`, `security/audit-binary.test.mjs` |
| `InvalidKeyError` | `security/encryption-hardening.test.mjs` |
| `InvalidKmsProviderCapabilityError` | `unit/kms.test.mjs` |
| `InvalidPluginCapabilityError` | `unit/plugin-capabilities.test.mjs` |
| `KmsAuthenticationError` | `security/encryption-hardening.test.mjs`, `unit/kms.test.mjs` |
| `KmsEncryptionPlugin` | `package/package.test.mjs`, `security/encryption-associated-data.test.mjs` |
| `KmsProviderAuthenticationError` | `package/package.test.mjs`, `unit/kms.test.mjs` |
| `KmsProviderError` | `unit/kms.test.mjs` |
| `KmsProviderUnavailableError` | `package/package.test.mjs`, `unit/kms.test.mjs` |
| `MAX_FRAME_BYTES` | Export name checked. Standalone behavior open. |
| `ORIGINAL_TYPES` | Export name checked. Standalone behavior open. |
| `OperationAbortedError` | `security/audit-binary.test.mjs`, `unit/kms.test.mjs` |
| `OperationTimeoutError` | `integration/worker.test.mjs`, `security/audit-binary.test.mjs` |
| `PACKR` | `security/audit-parser.test.mjs`, `security/resource-limits.test.mjs` |
| `PIPEX_MANIFEST_KEY` | Export name checked. Standalone behavior open. |
| `PipeXError` | `unit/typed-errors.test.mjs` |
| `PipelineAbortedError` | `unit/typed-errors.test.mjs` |
| `Plugins` | Export name checked. Standalone behavior open. |
| `PostQuantumEncryptionPlugin` | `integration/file-reencryption.test.mjs`, `security/encryption-associated-data.test.mjs` |
| `TypedPipeline` | `types/typed-pipeline.test.ts` |
| `UNPACKR` | Export name checked. Standalone behavior open. |
| `UnsupportedAlgorithmError` | `unit/typed-errors.test.mjs` |
| `UnsupportedKmsOperationError` | `package/package.test.mjs`, `unit/kms.test.mjs` |
| `UnsupportedReverseError` | `integration/worker.test.mjs`, `security/hardening.test.mjs` |
| `UnsupportedStreamingError` | `unit/kms.test.mjs` |
| `ValidationError` | `security/resource-limits.test.mjs`, `unit/typed-errors.test.mjs` |
| `ValidationPlugin` | `security/audit-parser.test.mjs`, `security/resource-limits.test.mjs` |
| `WorkerPoolCloseError` | `integration/worker.test.mjs`, `package/package.test.mjs` |
| `WorkerPoolClosedError` | `integration/worker.test.mjs` |
| `WorkerPoolPlugin` | `integration/worker.test.mjs` |
| `WorkerQueueFullError` | `integration/worker.test.mjs`, `package/package.test.mjs` |
| `WorkerTaskError` | `integration/worker.test.mjs` |
| `assertExists` | Export name checked. Standalone behavior open. |
| `assertKnownValueByteLimit` | Export name checked. Standalone behavior open. |
| `assertMessagePackFrameLimits` | `security/audit-parser.test.mjs` |
| `assertOriginalType` | Export name checked. Standalone behavior open. |
| `assertReversiblePipeline` | Export name checked. Standalone behavior open. |
| `assertStreamingPipeline` | Export name checked. Standalone behavior open. |
| `buildByteLimitTransform` | Export name checked. Standalone behavior open. |
| `buildFallbackTransform` | Export name checked. Standalone behavior open. |
| `buildFrameLimitTransform` | Export name checked. Standalone behavior open. |
| `buildKnownValueByteLimitTransform` | Export name checked. Standalone behavior open. |
| `buildManifest` | Export name checked. Standalone behavior open. |
| `buildManifestExtractTransform` | Export name checked. Standalone behavior open. |
| `buildManifestHeaderTransform` | Export name checked. Standalone behavior open. |
| `buildNdjsonTransform` | Export name checked. Standalone behavior open. |
| `buildObjectLimitTransform` | Export name checked. Standalone behavior open. |
| `buildTransformChain` | Export name checked. Standalone behavior open. |
| `createPackrStream` | Export name checked. Standalone behavior open. |
| `createUnpackrStream` | Export name checked. Standalone behavior open. |
| `detectType` | Export name checked. Standalone behavior open. |
| `fromBuffer` | Export name checked. Standalone behavior open. |
| `getKmsProviderCapabilities` | `package/package.test.mjs`, `unit/kms.test.mjs` |
| `getPluginCapabilities` | `unit/kms.test.mjs`, `unit/plugin-capabilities.test.mjs` |
| `hasStreamSupport` | Export name checked. Standalone behavior open. |
| `inspectEncryptionEnvelope` | `unit/encryption-inspection.test.mjs` |
| `isManifest` | Export name checked. Standalone behavior open. |
| `makeContext` | Export name checked. Standalone behavior open. |
| `migrateFiles` | Export name checked. Standalone behavior open. |
| `postQuantumTlsOptions` | `security/post-quantum-policy.test.mjs` |
| `resolveEncryptionPlugin` | `integration/file-verification.test.mjs` |
| `resolveOutputPath` | Export name checked. Standalone behavior open. |
| `runPipeline` | Export name checked. Standalone behavior open. |
| `signFile` | `integration/file-tools.test.mjs` |
| `supportsKmsOperation` | `unit/kms.test.mjs` |
| `supportsOperation` | `unit/plugin-capabilities.test.mjs` |
| `supportsPostQuantumEncryption` | `integration/file-reencryption.test.mjs`, `security/encryption-associated-data.test.mjs` |
| `supportsReverse` | Export name checked. Standalone behavior open. |
| `supportsZstdCompression` | `security/zstd-compression.test.mjs` |
| `toBuffer` | Export name checked. Standalone behavior open. |
| `typedPipeline` | `types/typed-pipeline.test.ts`, `unit/typed-pipeline.test.mjs` |
| `verifyFileSignature` | `integration/file-tools.test.mjs` |
| `withRetry` | Export name checked. Standalone behavior open. |

## Rust acceptance boundary

The synchronous internal executor borrows a fixed list of typed transforms. An
optional reverse transform represents reverse capability. Preflight examines the
entire list before reverse execution. The executor passes each stage its output
budget and checks the returned length before another stage can run. Cancellation
is cooperative at stage boundaries. A synchronous abort inside a stage takes precedence over its returned error or oversized buffer. A stage returns its typed failure to stop the
operation. Ownership and local scope release the in-flight buffer on early return.

The M01 identity binding shares the length checks. Node dispatch, request events,
timeouts, retries, asynchronous cancellation races, and
asynchronous work that outlives a rejected request require separate acceptance
before any production routing. No Rust-to-JavaScript mapping for new failures is
part of this draft.

## M03a frame scanner

The unpublished Rust core scans chunks without decoding values. It keeps a
remaining-value counter for nested containers, a partial length header and a
payload byte count. Chunk memory belongs to the caller. The shared vectors in
`test/fixtures/frame-limits.txt` pin end offsets and rejection categories against
the TS batch assertion and stream transform. Both suites exercise every two-part
split and byte-at-a-time input. The empty input contains zero frames.

These fixtures cover structural acceptance for nonnegative integer limits within
the JavaScript safe-integer range. Decoded extension values, malformed JS limit
arguments and stream output already delivered before a later error are outside
this comparison. Rust reports cumulative completed frames for successful chunks.

### Subsequent review units

1. Capture the existing binary/stream manifest writer and reader profiles,
   including timestamp normalization and legacy fixtures. Review the wire and
   manifest logic separately before connecting any native reader.
2. Establish reference inputs and expected verification or rejection from
   `test/unit/plugins.test.mjs`, `test/unit/typed-errors.test.mjs` and
   `test/security/zstd-compression.test.mjs` before any hash or compression port.
