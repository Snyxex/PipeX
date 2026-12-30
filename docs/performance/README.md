# Performance and worker pools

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

These are example limits, not all defaults. See [resource-limit details](../guides/production.md#resource-limits).

## Framed encryption and engine overhead

- **Framed AEAD buffer handling:** `EncryptionPlugin` and `PostQuantumEncryptionPlugin` reuse per-operation `nonce`, `aad`, and stream `frameBodyBuffer` scratch buffers instead of allocating them per 64 KiB frame. Buffer encryption pre-allocates the exact output buffer size and single-frame decryption returns the verified buffer directly; temporary cryptographic buffers are zeroed on completion, error, or cancellation.
- **Engine dispatch:** `DataEngine` caches its frozen `pipeline` view when plugins are registered with `use()` and short-circuits event emission when an event (such as `progress`) has no active listeners.

## Local worker pools

`WorkerPoolPlugin` runs only caller-owned module exports in local Piscina worker
threads. It is not a scheduler or durable job system. No demo encryption or
built-in XOR transform is exported by the package.

```ts
const workers = new WorkerPoolPlugin({
  filename: new URL('./worker.mjs', import.meta.url),
  processName: 'transform',
  reverseName: 'restore',
  maxThreads: 4,
  maxQueue: 64,
  taskTimeoutMs: 30_000,
  closeTimeoutMs: 10_000,
});
```

The default worker count is the smaller of four and the host's available CPU
parallelism; workers are created lazily. The default queue holds 64 waiting
tasks. The implementation caps configuration at 128 workers and 100,000 queued
tasks. Admission is rejected before copying or transferring input once all
worker and queue slots are occupied. The rejection is a typed
`WorkerQueueFullError` with code `WORKER_QUEUE_FULL`; callers should apply
upstream backpressure or retry outside the pool.

Each task combines its caller `AbortSignal` with `taskTimeoutMs`. When
`taskTimeoutMs` is omitted, the central `operationTimeoutMs` applies; an
explicit zero disables only the plugin-level timer. Cancellation and timeout
reject as `OperationAbortedError` and `OperationTimeoutError`. Worker handler
errors and unexpected worker exits reject as `WorkerTaskError`, so submitted
promises do not remain pending.

`close()` atomically stops admission, drains every accepted running or queued
task, and is bounded by `closeTimeoutMs`. Concurrent calls await the same
shutdown. `close({ force: true })` terminates running and queued work immediately;
those task promises reject as `WorkerTaskError`. A graceful-close timeout rejects
as `WorkerPoolCloseError` after terminating the pool. New work rejects as
`WorkerPoolClosedError` as soon as shutdown begins.

### Worker stream format migration

WorkerPoolPlugin 5 writes PXWK v1 streams: a five-byte magic/version header,
length-prefixed transformed task records, and an explicit end marker. Each
reverse task receives exactly one forward task result, independent of transport
chunk boundaries. Frame size/count and aggregate byte limits apply. The format
provides framing, not authentication; use an outer encryption or HMAC plugin
when required.

Binary worker processing retains the caller's raw transform format. Worker
streams from 4.x had no recoverable task boundaries and are rejected by 5.x.
Before upgrading, decode existing streams with the old application and its
original chunk-boundary contract, then re-encode them. Do not guess boundaries
or silently reinterpret raw bytes as framed records.

