# M04d — Compression migration contract

Reference: CompressionPlugin 3.0.0, src/plugin/compression.ts.
Node.js 24 and 26 remain the migration target.

| Codec | Wire byte | Level range | Default |
| --- | --- | --- | --- |
| none | 0 | not accepted | none |
| gzip | 1 | 0–9 | 6 |
| brotli | 2 | 0–11 | 11 |
| zstd | 3 | 1–22 | 3 |

The one-byte prefix precedes a standard codec payload. Reverse dispatch uses
the incoming prefix, not the configured writer type. Preserve existing
dictionary semantics: Zstandard accepts an optional copied dictionary of
1–1048576 bytes. Native Zstandard encoding must enable a checksum and restrict
windowLog to 23; decoding must cap windowLogMax at 23. Preserve binary
pledged source size and separately test streaming frames.

The plugin input budget is max(maxInputBytes, maxOutputBytes). The encoded
output budget includes the prefix; decoded output is bounded separately.
Never trust compressed content sizes for allocation. Enforce the limit
during decoding, not after collecting an unlimited output. Streaming readers
may deliver earlier bytes before a later corruption or limit failure;
compression provides no authenticity.

Native acceptance:
- Use maintained codec libraries, generated Cargo.lock and reviewed licenses.
- Support independent legacy/reference vectors, native-to-TS and TS-to-native
  round trips for each codec, binary and fragmented streaming paths.
- Do not require byte-identical compressed output across codec versions;
  verify semantic interoperability and required format parameters.
- Check empty frames, invalid headers, corruption, truncation, concatenation
  and trailing input against the reference before choosing native behavior.
- Verify dictionary interoperability, window limits, expansion limits and
  cancellation/backpressure. Preserve existing error classes for explicit
  checks; capture codec-specific errors separately.
- Keep existing Node Zstandard runtime capability checks until native support
  is fully verified and the public capability policy is explicitly updated.
- No production routing until verified on the supported runtime matrix.

Evidence: test/fixtures/compression-migration.json includes independently
generated Python gzip, Brotli and system libzstd frames, plus pass-through
packets. These are decoder vectors, not exact current writer output.
The libzstd vectors use the default one-shot encoder without an explicit
checksum flag; they do not establish native writer checksum compliance.
The integration tests are authored but not executed against the built
PipeX package. No native codec dependencies or lockfile changes in this unit.
