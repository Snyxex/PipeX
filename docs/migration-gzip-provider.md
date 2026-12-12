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
