# M03b — Manifest compatibility reference

Base: M03a, 8e886cdb6bae951e377cb4ab679a52b2282c8547.
This review unit captures reference behavior only; it does not switch production routing.

## Existing contracts

- The manifest is a MessagePack object with version 1, plugin identifiers in order, and a Unix millisecond timestamp. Validation accepts a nonnegative JavaScript safe integer timestamp, at most 256 plugin strings, each at most 256 UTF-16 code units. Unknown fields are not rejected by isManifest.
- Binary packWithManifest writes exactly two frames and rejects configured plugins. Binary unpackWithManifest structurally checks the input, requires exactly two frames, validates the first as a manifest and returns both decoded values. Nonempty plugin metadata is allowed by this inspection API; it is not proof of authenticity.
- Stream and file serialization writers prepend an empty-plugin manifest even without payload frames. Their extraction transform considers only the first decoded frame; a valid nonempty plugin list is rejected by the controller. An invalid or absent manifest is not automatically rejected by that transform and may be treated as payload.
- Existing legacy bytes in test/security/audit-parser.test.mjs cover msgpackr 1.12.1, including contextual extensions. The new tests reuse the historical header.
- Serialization is not authentication. Never use received manifest metadata as an authorization or cryptographic trust decision.

## Native implementation acceptance (subsequent review)

1. Establish golden byte fixtures for timestamp encoding boundaries, including safe-integer values encoded as floating-point or integer representations, and current writer output with normalized time.
2. Expose bounded frame boundaries from the structural scanner before decoding. Preserve incomplete input and resource-limit classifications; no unbounded buffering or allocations from untrusted declared lengths.
3. Compare native manifest decoding against TypeScript, including field order, duplicate keys, unknown fields, UTF-16 length semantics and malformed input. Explicitly document any unsupported MessagePack representation; do not silently narrow the production reader.
4. Verify binary, fragmented stream and file behavior separately, including missing/invalid manifests, extra frames, empty input, event ordering, cancellation, limits and atomic file failure behavior.
5. Keep JavaScript-specific decoded value semantics in the adapter until independently verified. Do not claim general MessagePack parity from header tests.
6. Run existing quality:ci, the new reference tests, locked Rust tests, formatting and Clippy before any routing change. Native Jenkins gates and the failed parent PR checks remain open.

## Verification status

Source inspection only for this draft. The new reference tests have not been executed in the authoring environment. CI and review are required; the draft is not evidence that native manifest handling is implemented.
