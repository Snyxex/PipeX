# Application integrations

## Logging and events

```ts
engine.setLogger({
  info: (message, context) => logger.info(context, message),
  warn: (message, context) => logger.warn(context, message),
  error: (message, context) => logger.error(context, message),
  debug: (message, context) => logger.debug(context, message),
});

engine.on('progress', (bytes, requestId) => metrics.bytes.add(bytes, { requestId }));
engine.on('error', (error, requestId) => logger.error({ requestId, error }, 'PipeX operation failed'));
```

Logger and event-listener exceptions are isolated from transformation work. Audit logging is awaited and may fail the caller after transformation completion; operate the audit sink accordingly.

## Audit logging

```ts
engine.setAuditLogger({
  async log(record) {
    await auditStore.append(record);
  },
});
```

Audit records include request ID, operation, plugin chain, timestamp, and operation metadata. They do not contain payload bytes.

Binary, file, and stream controllers emit the same audit record shape. Awaitable APIs propagate audit-sink failures to the caller. The writable adapters `into` and `reverseInto` delay `finish` and propagate audit failures to the calling stream pipeline. The duplex serialization adapters `pack` and `unpack` report late audit failures through the engine's `error` event because their readable side may already be complete.

## KMS providers

`KmsEncryptionPlugin` 2.1 adds provider capability discovery, sanitized error
classification, and provider-call deadlines without changing the `PXKM` v1
ciphertext format introduced by plugin version 2.0.

Use a unique 32-byte key for AES-256-GCM or ChaCha20-Poly1305 and obtain it from a secret manager. Never embed production keys in configuration files or source code.

```ts
import {
  DataEngine,
  KmsEncryptionPlugin,
  KmsProviderAuthenticationError,
  KmsProviderUnavailableError,
  getKmsProviderCapabilities,
  type KmsProvider,
} from '@snyxex/pipex';

const kms: KmsProvider = createKmsProvider();
console.log(getKmsProviderCapabilities(kms));
// { encrypt: false, decrypt: true, generateDataKey: true }

const engine = new DataEngine().use(new KmsEncryptionPlugin({
  kms,
  keyId: 'production/data-pipeline',
}));
```

The KMS plugin is binary-only. Use `binary.run()` and `binary.undo()` or provide an application-level framed transport for large streams.

Provider methods receive a request-local `AbortSignal`. The engine operation
deadline applies to every provider call; direct plugin calls use the same
central `operationTimeoutMs` default. A provider that cannot physically cancel
an in-flight SDK request may finish in the background, but PipeX stops waiting
at the deadline and clears any plaintext data key returned later.

Provider methods are optional. Declare a compatibility stub as unsupported so
PipeX never calls it:

```ts
const provider: KmsProvider = {
  capabilities: { encrypt: false, decrypt: true, generateDataKey: true },
  async encrypt() { throw new Error('legacy stub'); }, // never called by PipeX
  async decrypt(envelope, keyId, { signal } = {}) { /* adapter */ },
  async generateDataKey(keyId, { signal } = {}) { /* adapter */ },
};
```

Omitted capability flags are derived from method presence. A capability marked
`true` without an implementation is rejected. `KmsEncryptionPlugin` requires
`generateDataKey`; a provider without `decrypt` remains usable for forward-only
encryption and the plugin advertises `reverse: false`.

Provider adapters should translate credential rejection to
`KmsProviderAuthenticationError` and transient service/network unavailability
to `KmsProviderUnavailableError`. PipeX preserves those classifications as
sanitized errors. Unknown provider exceptions become `KmsProviderError`.
Provider exception messages, key IDs, envelopes, tokens, and payloads are not
copied into PipeX error messages or log contexts.

## Failure sinks

```ts
class RemotePlugin extends BasePlugin {
  readonly name = 'remote';
  readonly version = '1.0.0';
  retryOptions = { attempts: 3, backoff: 'exponential' as const, delayMs: 100 };
  // process() implementation
}

engine.setDlq(createWriteStream('./var/pipex.dlq', { flags: 'a', mode: 0o600 }));
```

Retries are capped by engine limits and honor cancellation. `dlq` and
`setDlq()` are retained compatibility names for an optional failure sink; the
value is always a `Writable` created and owned by the caller. PipeX does not
create storage, serialize records, end the stream, retain failed chunks for
later delivery, replay failures, manage jobs, or schedule delivery attempts.

For chunk-independent fallback transforms, PipeX writes the original failed
chunk once after plugin retries are exhausted and then rejects the operation
with the plugin error. A `false` result from `write()` pauses completion until
`drain`. Sink errors and premature closure fail the operation, and cancellation
removes the temporary `drain`, `error`, and abort listeners. Native plugin
streams manage their own failure semantics and do not use this fallback hook.

The sink receives raw input bytes, not a redacted error envelope. Those bytes
may contain plaintext, credentials, personal data, or other secrets. The caller
is responsible for access control, encryption, retention, redaction, monitoring,
stream lifecycle, and any persistence or replay policy. Structured failure
context remains available separately through PipeX logging and error handling;
PipeX never logs the failed chunk itself.

`failureSink` may be considered later as a clearer additive alias. No rename or
removal of `dlq`/`setDlq()` is made in the Standard Core.

