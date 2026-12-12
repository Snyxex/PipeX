# M08b — Gzip provider candidate

The staged gzip_provider.rs uses flate2 GzEncoder and MultiGzDecoder
with the existing compression_wire bounded sink. It supports levels 0–9,
default 6 via the framing layer, concatenated members, and codec trailer
validation. Output limits include the PipeX prefix for encoding and bound
expansion during decoding. Other codecs fail closed in this provider.

Dependency candidate: flate2 1.x with reviewed Rust backend and exact
Cargo-resolved version. Review license, MSRV, advisories and transitive
dependencies. No dependency or module registration yet; Cargo and the
generated lockfile remain a prerequisite. Do not disable --locked.

Five staged Rust tests cover existing vectors, all levels, concatenated
members, truncation, CRC corruption, limits and unsupported codecs.
The existing binary gzip and Brotli vectors were independently decoded
and reproduced locally; the binary Zstandard vector decoded correctly.
This is not a native-provider test. The Rust candidate remains uncompiled.

Node gunzip compatibility for trailing zero padding, malformed optional
headers and concatenation must be checked before activation. Native
streaming, cancellation checkpoints, bounded codec-internal allocations,
cross-language writer/reader tests and production routing remain open.
Do not claim byte-identical compression across implementations.

## M08b local compatibility check

On baseline `038064025142a4209440674a7b17577862dd38ca`, the binary
CompressionPlugin on Node 24.22.3 and 26.15.0 produced and decoded the
following synthetic PipeX packet containing ASCII `a`:

```text
011f8b08000000000000034b040043beb7e801000000
```

The unchanged candidate was compiled separately with Rust 1.88.0 and
flate2 1.1.11 (rust_backend, miniz_oxide 0.9.1, default features off).
The comparison appends each suffix to that packet. A second member
means the same packet without the PipeX prefix.

| Suffix (hex) | TS on both Node versions | Rust candidate |
| --- | --- | --- |
| Empty | a | a |
| Second member | aa | aa |
| 00, 0000, or 0001 | a | Provider error |
| 00 followed by second member | a | Provider error |
| 01, 0100, 1f, or 1f8b | Rejects | Provider error |

All five candidate tests passed in the isolated probe, including existing
decoder fixtures, levels, concatenation, CRC/truncation and bounded output.
They do not exercise the differing suffix behavior. In the tested Node
binary path a zero immediately after a complete member also masks subsequent
nonzero bytes. Accepting only all-zero suffixes would still diverge.
Registration awaits review of that behavior.

## Per-member decoder probe (registration blocked)

The unregistered revision reads one member at a time into the same bounded
sink and inspects the remaining slice only after a successful decoder EOF.
The executable binary reference is
`node --test test/integration/gzip-member-boundaries.test.mjs`.
All three tests passed on Node 24.22.3 and 26.15.0.

A second discrepancy appeared with the optional Gzip FNAME field. Start with
the packet for "a" above, set FLG to 0x08 and insert N ASCII A bytes followed
by NUL after the ten-byte Gzip header. Use the packet size as the input
budget and 128 bytes as the output budget. Both Node versions decoded "a"
for N = 65535 and 65536. An isolated locked Rust 1.88.0 build of this
candidate with flate2 1.1.11 returned Ok([97]) for 65535 and Err(Provider)
for 65536. The underlying GzDecoder reported InvalidInput, "gzip header
field too long". The synthetic packets contain no suffix and have identical
DEFLATE payload and trailer. The discrepancy precedes suffix handling.
The workspace provider remains unregistered pending review.

## Registered internal binary provider

The preceding sections record the earlier candidates. The registered provider
uses flate2 1.1.11 (MIT OR Apache-2.0, MSRV 1.67) with default features off
and zlib-rs 0.6.9 (Zlib, MSRV 1.75). The two new locked crates built under
Rust 1.88.0 without an external zlib or a new native toolchain.

Decompress::new_gzip(15) delegates parsing and checksum validation to the
backend. Each call advances the input slice and writes into the shared bounded
sink according to total_in and total_out. An 8192-byte scratch buffer is
reused across calls and members. StreamEnd marks a validated boundary.
Without StreamEnd, a call that consumes and produces zero bytes fails.
The framing layer returns collected bytes only after successful completion.

Node 24.22.3 and 26.15.0 each passed 102 binary comparisons against the
isolated candidate and again against the registered crate. These included
65,535- and 65,536-byte names and comments, combined fields with valid and
invalid FHCRC, CRC32 and ISIZE failures, truncated second members, suffixes,
cumulative limits and cross-reading empty, binary and multi-buffer payloads
at levels 0–9. The permanent binary reference and native provider tests
retain the member, header and budget regressions. The format contract concerns
reader compatibility; encoder byte identity and native streaming are outside
this check. Production selection continues to use the existing SDK path.
