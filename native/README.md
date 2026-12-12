# Internal Buffer parity check

From the repository root on Linux with Node 24, install the existing npm dependencies with
`npm ci` and use the Rust toolchain in `rust-toolchain.toml`. The synchronous
identity operation receives the same input and output budgets in either
direction and returns the original buffer. Only the smoke test loads the addon.

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked -p pipex-napi
cp target/debug/libpipex_napi.so target/pipex_napi.node
node native/smoke.mjs
```

The smoke uses the built package entry point as the reference. Run
`npm run build` first if the package output is missing or stale.

## M03f native compatibility gate

The native manifest smoke exercises both directions with the existing TypeScript
MessagePack implementation. It compares decoded semantics, not byte identity
with every current TypeScript writer representation. The historical header is
also checked byte for byte.

Run the commands above followed by:

```sh
node native/manifest-smoke.mjs
```

Jenkins requires rustup on the administrator-provisioned Linux agent and
installs the pinned Rust 1.88.0 toolchain with rustfmt and Clippy. Missing tools
or a failing check fail the build; the native gate is not optional.
The existing same-repository/main-only PR restriction remains unchanged.
Stacked PRs targeting a migration branch are rejected by that policy.
Use eligible branch builds for development feedback; those builds do not
replace final PR validation against main.

The manifest NAPI functions are internal test interfaces, not npm exports.
JavaScript argument conversion happens before the Rust limits and may allocate
or normalize strings. This interface is not approved for untrusted production
inputs. Unsupported manifest representations remain on the existing TS path.
No change to the default production implementation is made.

## Native migration runtime support

The native generation raises the minimum Node.js version to 24. Node.js 22
is intentionally no longer supported for this generation. CI validates Node 24
and 26; the existing released TypeScript generation retains its historical
support policy. This is a breaking runtime requirement, not a claim that every
Node 24 patch provides every optional post-quantum capability. Existing runtime
capability checks remain mandatory. No release or version bump is performed in
this migration draft.

## M07a internal engine bridge

Run `node native/engine-smoke.mjs` after the existing native build.
NativeEngine accepts explicit numeric configuration and exposes an async
identity operation, active-operation count and async close. Input is copied
into Rust-owned memory before dispatch. The existing per-engine worker and
operation budgets apply after snapshot allocation. The native task is
submitted synchronously; libuv AsyncTask waits on the result off the JS
thread. This consumes a libuv worker while waiting, so it is not the final
scalable async design. Thread startup and input copy occur synchronously.
Close consumes the engine; timeout may leave non-cooperative work running.
No per-request AbortSignal bridge or prompt rejection timer is exposed yet.
Errors are internal typed debug labels, not the public SDK error contract.
The addon is not exported by the package and production routing is unchanged.
The smoke and Rust build have not been executed in the authoring environment.

## M07b internal cancellable request bridge

NativeEngine.startIdentity returns a single-consumption NativeRequest.
Cancellation remains available after wait transfers the receiver to AsyncTask.
The internal TypeScript adapter rejects promptly on AbortSignal and observes
the actual native promise, optionally tracking it for SDK admission. A late
result is not forwarded. Native work retains its operation lease until it
settles. Cancellation is cooperative; it does not interrupt blocking I/O.
The existing native deadline remains checked in workers, not an independent
prompt rejection timer. Callers can supply a timeout AbortSignal.
Error translation currently matches exact internal labels; a structured,
versioned error protocol is still required before public routing. Unknown
native errors are sanitized. A libuv worker is still occupied by each wait;
completion notification without blocking libuv remains outstanding.
Run `node native/async-bridge-smoke.mjs` after the addon and SDK build.
The smoke includes a controlled pending promise to test cancellation races.
Compilation and runtime tests have not been performed in the authoring
environment. No dependency, lockfile, release or production routing changes.

## M07c internal backend selection

The identity-only seam in backend.ts defaults to TypeScript. Explicit
native-experimental mode loads the fixed repository-local addon and
requires internal protocol version 1. No auto fallback, download or
caller-specified addon path. This version check occurs after loading the
trusted local binary; it does not authenticate a binary before execution.
Capabilities describe only this seam, not the existing public SDK.
Both modes enforce identity byte limits and pre-abort checks. Native
mode additionally uses the worker admission and cancellation bridge.
TypeScript mode is a buffer-copy reference, not a full DataEngine backend;
its operation concurrency and task tracking are not equivalent yet.
Close is idempotent and rejects new work. No changes to public package
exports, routing or dependencies. The native backend smoke requires the
built addon and SDK; missing-addon and ABI mismatch tests remain open.
Run node native/backend-smoke.mjs after the existing build steps.
Compilation and runtime validation remain outstanding.
