# M06c — Native worker scheduling foundation

Reference: src/plugin/worker.ts, WorkerPoolPlugin 5.0.0.
Shared migration/pipex-v2 branch, PR #50, Node >=24.

The reference plugin executes caller-owned ESM/CJS modules with Piscina.
Preserve that adapter and its named forward/reverse exports. Native jobs
are a distinct trusted execution path, not an arbitrary JavaScript runtime.

The Rust Scheduler is a single-owner FIFO admission state machine.
It caps outstanding jobs at maxThreads + maxQueue, matching reference
admission, and caps active jobs at maxThreads. Pending jobs may temporarily
occupy available worker slots before dispatch. Configuration bounds:
1–128 threads, 1–100000 queued jobs. Reference defaults are min(4,
available parallelism), at least 1, queue 64, task timeout inherited
from operation timeout, close timeout 30000 ms. Defaults and timers remain
adapter responsibilities.

Drain rejects new jobs and dispatches previously accepted jobs; stop
returns pending jobs and prevents additional dispatch. Neither operation
pretends that active jobs have terminated. Active capacity is released
only by actual completion. Pending cancellation preserves order.
The caller owns rejected/cancelled jobs and must settle their results.

This module is not a running thread pool. Next integration requires
synchronized ownership, worker startup and joins, unique task IDs,
exactly-once settlement and active-slot release even on panic,
cooperative cancellation, deadlines including queued time, and explicit
shutdown timeout behavior. Rust threads cannot safely be forcibly killed.
Bound retained input/output bytes as well as job count; job count alone
does not bound memory. Never run untrusted callbacks on native workers.
Do not block the Node event loop. Preserve reference error mapping and
Piscina behavior for JS modules.

PXWK v1 stream wire contract remains: magic PXWK and version byte 1,
u32 BE frame length followed by transformed bytes, terminal length
0xffffffff. Zero-length frames are legal, maximum frame size is
min(maxFrameBytes, 0xfffffffe), trailing/incomplete data rejected.
Preserve per-frame ordering, limits and stream cancellation.
A separate unit must implement and validate native PXWK framing.

Six Rust tests cover FIFO, admission, active limits, pending cancellation,
draining, stop and configuration. Tests not compiled or executed.
No production routing, thread creation, dependency or lockfile changes.

## M06d — PXWK wire implementation

The incremental Rust decoder accepts arbitrary fragmentation, including
zero-length frames, and buffers at most one frame's logical payload.
It checks input, frame size and count before collecting each payload,
requires the terminal marker and rejects trailing data. Errors are sticky.
The synchronous consumer receives complete opaque frames; transformed
output accounting and async worker dispatch remain external. Allocation
is incremental, not a reservation based solely on a declared frame size.
The batch encoder sizes the framed output before allocation and reserves
the terminal marker. Five Rust tests cover exact bytes, all two-part
splits, bytewise input, empty frames, invalid headers, truncated prefixes,
trailing data, limits and consumer failures. Tests are authored, not run.
No public routing, native worker execution or dependency changes.

## M06e — Native thread executor

Pool runs trusted native function pointers on persistent Rust threads.
Mutex/Condvar coordinate the existing FIFO scheduler. Tickets have unique
pool-local IDs, individual cancellation and one result channel. Absolute
deadlines include queued time; checks occur before and after the task,
and cooperative tasks must poll Context during work. Queued cancellation
and expiry are settled on dispatch (or force stop), not immediately.
Admission charges input Vec capacity until execution exits. This is not a
whole-process memory cap: task working memory and completed results retained
by tickets are outside this budget. Tasks must respect max_output before
allocation; the executor additionally checks returned length.
Unwinding task panics are mapped to a typed error and release the slot;
abort-mode panics cannot be caught, and the process panic hook may log.
Production panic redaction and non-panicking provider review are required.
Graceful shutdown drains; force stop aborts pending jobs and signals active
jobs. A shutdown timeout requests stop but does not kill a native thread.
A later shutdown can join; Drop requests stop without waiting indefinitely.
Explicit shutdown is required for a join guarantee. Non-cooperative tasks
may outlive Pool. No JavaScript callback execution, NAPI async bridge,
preemptive cancellation or production routing. Blocking wait/shutdown
must not execute on the Node event loop.
Six Rust tests cover execution, admission, deadlines, cancellation, panic,
output limit, drain and stop. Authored, not compiled or executed.
