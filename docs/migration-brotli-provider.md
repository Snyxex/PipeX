# M08c binary Brotli provider

The internal Rust provider implements codec byte 2 in the compression wire
layer. The SDK continues to use CompressionPlugin and Node zlib. The binary
reader returns the first complete stream, including an empty one. It ignores
remaining bytes, even a second complete stream. The input budget applies to
the whole framed packet, including this suffix. Missing end markers and the
large-window extension are rejected.

The writer uses qualities 0–11 (default 11 from the existing wire layer)
and lgwin 22. Encoding charges the prefix to the output budget. The decoder
uses strict standard-window mode (up to 24 window bits) and reuses an 8 KiB
output buffer. Input is presented in slices of at most 8 KiB because the
library bit reader uses 32-bit input offsets. The bounded sink enforces the
output limit on each write. The framing layer only releases the accumulated
bytes after the provider succeeds. Truncation and exhausted budgets return
errors even if earlier chunks were decoded. Codec working memory is separate
from the output budget and depends on the standard Brotli window and codec
parameters.

## Dependencies

Cargo resolved brotli 9.1.5 (BSD-3-Clause AND MIT, declared MSRV 1.59.0)
with std and safe. Its three dependencies are brotli-decompressor 6.4.2
(manifest license BSD-3-Clause/MIT), alloc-stdlib 0.3.0 and alloc-no-stdlib
3.0.0 (both BSD-3-Clause). Those three manifests omit rust-version. All four
built with the pinned Rust 1.88.0 on Linux. No system Brotli library is needed.

## Verification scope

The existing empty and binary compression-migration.json records remain the
independent payload fixtures. The new integration tests also cover synthetic
records for ASCII A generated with Node zlib at quality 5 and lgwin 10, 24
and extended 25. For the last record the producer explicitly enabled
BROTLI_PARAM_LARGE_WINDOW; a decoder with that extension enabled read A.
The SDK's binary reader and the strict Rust decoder reject that record.

A temporary cross-language harness exercised all twelve levels and the
default with empty, binary and 32,769-byte inputs. Both readers checked
the other writer's output. Each Node version (24.22.3 and 26.15.0) passed
111 comparisons against the isolated codec and 111 against the registered
provider, including truncated prefixes, suffixes, concatenation and output
budgets. Encoder bytes may differ. The Rust tests additionally round-trip
incompressible synthetic data spanning multiple input and output chunks.
Testing used Linux; other architectures and multi-gigabyte payloads were
not exercised.

Run the permanent reference checks with
`node --test test/integration/brotli-boundaries.test.mjs` after building
the SDK. Run the provider tests with
`cargo test --locked -p pipex-core --lib brotli_provider::tests`.
