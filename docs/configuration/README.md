# Configuration and resource limits

Every engine has conservative defaults. Tune them for the workload instead of disabling them:

```ts
const engine = new DataEngine({
  maxInputBytes: 64 * 1024 * 1024,
  maxOutputBytes: 256 * 1024 * 1024,
  maxFrameBytes: 8 * 1024 * 1024,
  maxFrames: 100_000,
  maxConcurrentOperations: 32,
  operationTimeoutMs: 5 * 60_000,
  maxRetryAttempts: 5,
  maxRetryDelayMs: 30_000,
  maxKmsEncryptedKeyBytes: 64 * 1024,
  maxKmsKeyIdBytes: 512,
});
```

The same values can be passed as `limits` to `DataEngine.fromConfig()`. That factory also wires supplied `logger`, `tracer`, `auditLogger`, `dlq`, `schema`, and `schemaRegistry` instances; it does not construct integrations from names or file paths.

All defaults are finite. `maxFrameBytes` applies to each top-level MessagePack
value, while `maxFrames` counts application values (the PipeX manifest is not an
application value). Incoming frame structure and declared string, binary, array,
map, and extension lengths are checked before decoding. PipeX's bounded wire
writers preserve Set, Error and RegExp using msgpackr moreTypes. The bounded
format includes their extension prefixes and their subsequent
value in the same logical frame. It permits payload-contained undefined, BigInt,
typed-array and timestamp extensions. C1, records, bundled strings, structured
references and unknown extensions are rejected; PipeX's encoders disable records,
bundles and structured cloning. Custom msgpackr extension registration is outside
this wire profile.

Native and buffer-based standard plugins receive the same immutable request
limits. Their temporary buffers and predictable output sizes are checked before
copying, cryptographic work, validation parsing, or worker transfer;
decompression uses the configured output bound. KMS encryption rejects outputs
that cannot fit even the smallest valid envelope before contacting the provider,
then rechecks the provider-supplied envelope size. The encrypted KMS data-key
field is bounded by the central `maxKmsEncryptedKeyBytes` limit (64 KiB by
default). Provider key identifiers are independently bounded as UTF-8 by
`maxKmsKeyIdBytes` (512 bytes by default).

`engine.limits` is frozen. Use `setLimits()` between operations; changing limits
while a request is active is rejected so a pipeline cannot observe mixed limits.

Callers can supply `{ signal, timeoutMs }` to binary, file, and stream operations. A timeout of `0` disables only the per-operation deadline; input and output limits remain active.

Deadlines stop waiting for plugin promises, including plugins that ignore their
signal. Non-cooperative work still occupies concurrency capacity until its
promise settles. Late results are discarded. This prevents repeated timeouts
from starting unbounded background tasks; use workers for terminable CPU work.
Synchronous work cannot be preempted, but cannot report success after its deadline.

See [engine configuration](../api/reference.md#engine-configuration-hooks-and-events).
