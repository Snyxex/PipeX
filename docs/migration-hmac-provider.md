# M08a — internal RustCrypto HMAC provider

The unpublished core registers `hmac_provider` and delegates HMAC-SHA-256
and HMAC-SHA-512 to RustCrypto. The SDK still runs its TypeScript hashing
plugin. The provider takes the key bytes produced by the SDK's UTF-8 encoding.
The existing wire helper checks input and output budgets before computing
a tag or allocating a packet. Verification uses `Mac::verify_slice` before
returning a borrowed payload.

Cargo resolves `hmac` 0.13.0 (MSRV 1.85) and `sha2` 0.11.3 (MSRV 1.88).
The direct dependencies and the added transitive lockfile entries declare
MIT or Apache-2.0 licensing. Both direct crates enable their zeroize feature.
The caller owns the input key bytes and the JS secret string. Clearing those
or all compiler-generated copies is outside the provider's guarantees.

Run `cargo test --locked -p pipex-core --lib hmac_provider::tests` for the
known SHA digests, eight independent SDK HMAC vectors, authentication failures,
truncation and budgets. After the SDK build, run
`node --test test/integration/hmac-migration-contract.test.mjs` for the
TypeScript binary/stream paths and agreement between the two fixture files.
See [the wire contract](migration-hmac-contracts.md) for fixture provenance
and the separate requirements for SDK routing and streaming.
