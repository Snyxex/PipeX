# M04a — HMAC migration contract

Runtime baseline: Node.js 24 and 26. Reference: HashingPlugin 3.0.0
in src/plugin/hashing.ts.

## Wire and behavioral invariants

- sha256 appends a 32-byte HMAC-SHA-256 tag; sha512 appends a 64-byte
  HMAC-SHA-512 tag. No header, padding or format version is added.
- The existing secret is a JavaScript string with a minimum of 16 UTF-16
  code units. Node encodes it as UTF-8 for HMAC. The compatibility adapter
  must preserve JS encoding semantics, including replacement of unpaired
  surrogates. This minimum length is not an entropy guarantee.
- Forward metadata hmac and reverse metadata verified_hmac are lowercase
  hexadecimal tags. Never add keys or plaintext to audit metadata.
- Verification uses a constant-time tag comparison from the selected
  cryptographic library. Failed verification must not return plaintext.
- Plugin input budget is max(maxInputBytes, maxOutputBytes), not merely the
  external input budget. Output budget applies to the complete tagged
  result or the verified plaintext, respectively.
- Reject a short tag, wrong key, modified payload/tag and budget violations
  with the existing HashingError/HASHING_FAILED contract.
- Stream signing can emit payload before its final tag. Stream verification
  cannot emit any plaintext before successful EOF authentication.
  Existing bounded aggregate buffering is a compatibility baseline;
  future spill-to-disk or framed authentication is a separate design.
- Keep cancellation, timeouts, worker dispatch and plugin registration
  behavior in the adapter until independently validated.

## Native implementation gate

Use maintained cryptographic dependencies with a generated, committed
Cargo.lock and verified compatibility with the pinned Rust toolchain.
Do not implement SHA or HMAC primitives locally. Native verification must
use the library's constant-time verification API. Bound allocations before
copying data; use appropriate zeroization for owned sensitive buffers and
document limitations of dependency-owned state and JS strings.
Test both directions against the reference vectors and the actual
TypeScript plugin. Do not route public API operations to the new core
until binary, streaming and error parity are independently verified.

## Evidence

test/fixtures/hmac-migration.json contains eight vectors with synthetic
public test keys. Tags were independently calculated using Python's
standard-library hmac. test/integration/hmac-migration-contract.test.mjs
covers wire bytes, metadata, fragmentation, wrong keys, tampering,
truncation, authentication-before-output and exact resource budgets.

The TypeScript integration tests have been authored but not executed
against the built package in the authoring environment. The native
cryptographic dependency and implementation are not included in this
review unit: Cargo is unavailable and generating a valid dependency
lockfile requires a suitable toolchain and registry access.
