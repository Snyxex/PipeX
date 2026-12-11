# M08a — RustCrypto provider candidate (blocked on dependency activation)

The candidate in native/core/src/hmac_provider.rs uses RustCrypto SHA-256,
SHA-512 and HMAC with verify_slice. It preserves the existing hmac_wire
bounds and raw appended tag format. It accepts key bytes; the SDK remains
responsible for JS UTF-16 length validation and UTF-8 conversion.

Candidate dependency pair: hmac 0.12.1 and sha2 0.10.9 (compatible API
generation, not a claim that these are latest or security-approved).
References: https://docs.rs/hmac/0.12.1/hmac/ and
https://docs.rs/sha2/0.10.9/sha2/. Review advisories, MSRV, licenses,
transitive dependencies and secret-state zeroization before activation.

The file is deliberately not registered in lib.rs. Cargo.toml and Cargo.lock
remain unchanged. The authoring environment has no Rust/Cargo executable;
both Jenkins contexts on 17b0b2e8 report error. Do not manually invent
lockfile entries or disable --locked. Activation requires actual Cargo
dependency resolution with pinned Rust 1.88.0, lockfile review, module
registration, cargo fmt/test/clippy, and native/SDK interoperability checks.
The candidate contains three tests covering known SHA digests, eight
existing HMAC vectors, wrong keys, tampering, limits and truncation.
These Rust tests are not compiled or executed. The text fixture mirrors
the JSON vectors; guard against fixture drift in future CI.

Independent check during this milestone: all eight existing compression
fixtures match locally generated Python gzip, Brotli and libzstd outputs
byte for byte (including both empty and binary inputs). No fixture change
was necessary. This does not validate Rust codec providers.

No native HMAC stream implementation, SDK routing, production crypto
switch, new dependency or release is included.
