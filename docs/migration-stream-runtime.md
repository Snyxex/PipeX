# M06a — Synchronous stream runtime foundation

Shared branch migration/pipex-v2, PR #50. Node.js >=24.

The new internal Driver owns one transform, tracks accepted input bytes
and successfully reported sink writes, enforces input, output and chunk
budgets, and transitions from Open to Finished or sticky Failed.
A failed or aborted driver drops the transform immediately. Output is
written synchronously to a caller-provided Write sink without an internal
queue. Partial writes are supported. Output errors are sticky even if a
transform incorrectly ignores them. Finish includes sink flush.

Control checks run before processing, before sink writes/flush and after
transform operations. The caller supplies cancellation and deadline
checks. There is no timer, async executor, interruptible blocking I/O,
or Node backpressure integration yet. A synchronous sink can block;
a real asynchronous adapter must avoid blocking the JS event loop and
propagate downstream demand, cancellation and pending operation cleanup.
The driver does not bound transform-owned state or sink-owned buffers.
The caller must select chunk sizes and budgets consistent with existing
EngineLimits and distinguish external input from inter-plugin budgets.

Previously emitted bytes cannot be rolled back on error. Authenticated
transforms must enforce their existing security guarantees before
emission: HMAC verifies the whole input, PXAE verifies each frame and
requires authenticated final-frame success. File outputs require atomic
commit after full pipeline success. Drop is not cryptographic zeroization.

Six Rust tests cover identity fragmentation, exact budgets, terminal
failure, partial writes, ignored output errors, drop, cancellation and
sink failures. Not compiled or executed in the authoring environment.
No public routing, async binding, codec integration or dependency change.
