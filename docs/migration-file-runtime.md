# M06b — Secure file transaction orchestration

Reference: src/core/secureFiles.ts and fileMigration.ts.
Shared branch migration/pipex-v2, PR #50, Node >=24.

The Rust file runtime consumes already acquired capabilities from a trusted
platform transaction, runs the synchronous stream driver with one bounded
read buffer, flushes successful output and checks cancellation before commit.
Interrupted reads retry. Any read, transform, limit, flush or cancellation
failure prevents commit. Backend Drop must discard staged output and release
handles. Commit failure must leave the prior destination intact; successful
commit is the irreversible publication point. Cancellation racing commit
requires an explicit linearization contract in the async adapter.

This is orchestration, not a secure filesystem implementation. No pathname
resolution or OS-specific open/rename/cleanup implementation is included.
The existing TypeScript/Koffi backend remains production default. Do not
replace it with canonicalize plus ordinary path opens: that is not an
equivalent defense against races.

Native backend acceptance:
- Resolve allowed root and acquire stable directory/file capabilities before
  plugin execution. Reject symlink/reparse traversal, special files and
  same-file/hard-link aliases. Review platform-specific race guarantees.
- POSIX: directory-relative no-follow opens, nonblocking regular-file
  validation, close-on-exec, private staging directory and exclusive file,
  relative atomic rename and cleanup with pinned descriptors.
- Windows: pinned root and relative handle opens, reparse-point checks,
  identity validation and handle-relative rename/disposal.
- Preserve output on failure, including late authentication failure.
  Distinguish atomic visibility from crash durability; fsync policy is
  a separate requirement. Do not claim secure deletion of staged plaintext.
- Await outstanding I/O before closing handles. No event-loop blocking.
  Keep allowed-root and progress semantics, batch re-encryption preflight,
  dry run and per-file commit behavior in the adapter until validated.
- Run race, hard-link, symlink, reparse-point, cancellation and rollback
  integration tests on each supported platform.

Six Rust tests use synthetic in-memory transactions, not actual filesystem
operations. They cover publication, limits, terminal transform failure,
pre-commit cancellation, commit failure, invalid chunks and read errors.
Compilation, formatting and tests remain unexecuted. No native OS backend,
NAPI binding or production routing change.
