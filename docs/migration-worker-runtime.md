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
