# M06g — Unified native engine foundation

Shared branch migration/pipex-v2, PR #50, Node >=24.

Engine owns one operation manager and one native worker pool. External
binary input is checked before admission. An accepted operation obtains
a tracked-work lease that is transferred to the job, not to the result
ticket. Dropping the request does not release the active operation.
Queued and executing work check both the worker cancellation state and
the operation token/deadline. Rejected submissions drop their lease.
Worker settlement releases the lease before delivering the result;
forced stop also releases pending jobs before notifying their callers.

This is an internal binary task entry point, not the public DataEngine
replacement. Task functions remain trusted native function pointers.
Configuration is explicit; SDK defaults and public UUIDs remain external.
Blocking waits and shutdown must not run on the JS event loop.
No retry, audit, JS callbacks, stream/file integration, aggregate output
memory cap or asynchronous NAPI binding is supplied by this unit.

Five integration tests cover external input/output limits, dropped
request lifetime, cancellation, rejected admission and forced shutdown.
Authored but not compiled or executed. Production TypeScript routing
remains unchanged. No dependency or lockfile changes.
