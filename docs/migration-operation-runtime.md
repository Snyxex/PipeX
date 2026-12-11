# M06f — Operation lifecycle foundation

Reference: src/core/operations.ts, dataEngine.ts, resourceLimits.ts.
Shared branch migration/pipex-v2, PR #50, Node >=24.

The reference admission limit is per DataEngine, default 32, not global
across unrelated engines. Native Manager clones share one synchronized
admission counter. Each accepted operation owns a lease; tracked work
holds independent references until actual settlement. Caller finish or
cancellation cannot free capacity while tracked work remains. Tokens
alone do not retain capacity. IDs are internal monotonic pool-local
identifiers, not replacements for public request UUIDs.

Deadline checks use monotonic Instant, default supplied by SDK (300000 ms),
zero disables timeout and maximum is 2147483647 ms. Cancellation is
cooperative. The adapter must bridge AbortSignal, prompt caller rejection,
late-result disposal and executor tracking. No timer or asynchronous
interruption is implemented. Operation finish is idempotent and stops new
tracking through that handle. Acquire work leases before dispatch.
Explicit cancellation remains distinct from ordinary completion.

Retry behavior remains in the existing adapter pending a separate review:
never implicitly retry non-idempotent provider calls or work that has
already timed out but is still running. Preserve configured retry
attempts, delay caps, failure sink, audit and event contracts. Native
leases must be integrated with worker tickets, file transactions,
streams and buffer operations before claiming end-to-end admission.
Byte reservations, retries, audit, telemetry and public SDK integration
are not implemented here.

Six Rust tests cover shared capacity, tracked lifetime, cancellation,
deadline, concurrent admission and invalid configuration. Authored,
not compiled or executed. No dependency or production routing changes.
