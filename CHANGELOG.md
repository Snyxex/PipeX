# Changelog

Changes are documented here for users and downstream maintainers. Versioned releases are also listed under [GitHub Releases](https://github.com/Snyxex/PipeX/releases). This file is not a claim that the package has been published on npm.

## Unreleased

- Reduced per-frame allocations and buffer copies in framed AEAD encryption/decryption (`encryptBuffer`, `decryptBuffer`, `createEncryptionStream`, `createDecryptionStream`), cached `DataEngine.pipeline`, and added a zero-listener fast-path in `DataEngine.emit()`.
- Updated dependencies (`koffi` 3.6.0, `msgpackr` 2.1.6, `@types/node` 26.6.12, `tsdown` 0.23.13, `typescript` 7.1.2) and explicitly denied `koffi` install scripts in `allowScripts`.
- Removed orphaned `package.json` scripts (`lint:ci`, `typecheck:ci`, `test:vitest`, `coverage:vitest`) and aligned `CONTRIBUTING.md`, PR template, and documentation references with PipeX `1.1.2`.

## 1.1.2

- Enforce `PXAE` header algorithm match during authenticated encryption decryption.
- Add NIST/RFC cryptographic test vectors, fuzz tests, and threat-model / BSI TR-02102 security documentation.
- Generate CycloneDX SBOMs in the release pipelines.

## 1.1.1

- Added optional post-quantum enforcement for pipelines and detached file signatures, plus Node TLS options for hybrid key exchange and required ML-DSA handshake signatures.

- Added ML-KEM-512 and ML-KEM-1024 key encapsulation and detached file signatures with ML-DSA and SLH-DSA.
- Updated the AI skills for the PipeX 1.1 series.

## 1.1.0

- Added the verification and migration CLI, batch migration dry runs, detached RSA-PSS file signatures, and Zstandard dictionaries.

- Added encrypted file verification, input progress callbacks for file operations, and a resolver for application-managed key versions.

- Added recipient-key encryption for binary data, streams, and files using either ML-KEM-768 or the X-Wing hybrid suite on supported Node.js runtimes.
- Added runtime support checks and header inspection for encrypted data.
- Added a runnable rolling-upgrade and key-rotation example. Compatibility tests cover previously written classic and post-quantum packets.
- Added pipeline preflight checks for binary, file, and stream operations.
- Added atomic, streaming file re-encryption for classic and post-quantum encryption.
- Added optional authenticated associated data for classic, post-quantum, and KMS encryption.
- Added native Zstandard compression for supported Node.js runtimes, including stream and file transformations.
- Updated Koffi, Piscina, and the build toolchain. Jenkins refreshes the supported Node.js LTS patches before running checks.

## 1.0.4

- Updated runtime dependencies and the TypeScript, bundler, and npm toolchain. Added coverage for MessagePack data written by the previous version.

## 1.0.3

- Maintained Jenkins CI now validates current Node.js 22, 24, and 26 lines.
- Release checks cover package tarballs, clean consumers, a dependency audit, and repository AI-skill validation.
- Added open-source security, contribution, conduct, and release documentation.
- Retired unused Docker-based CI scripts that still referenced Node.js 20.
- Prepared a minimal consumer-facing npm tarball with release metadata and verified packaging tests.

## 1.0.2 — release candidate (not published to npm)

- Prepared the first npm distribution under the scoped name `@snyxex/pipex`; the unrelated unscoped `pipex` package is not this project.
- Kept the Standard Core ESM entrypoint and `@snyxex/pipex/plugins/kms` subpath, and aligned downstream examples and consumer tests.
- Added a protected, read-only release-candidate verification pipeline that audits dependencies, checks Git history, verifies packed consumers and archives the tarball digest.
- Fixed the GitHub dependency consumer smoke test by running a syntax-checked ESM fixture instead of an embedded import expression.
- Publication is pending separate verification and maintainer authorization.

## [1.0.1] - 2026-09-12

- Improved reliability of KMS provider timeout handling.

## [1.0.0] - 2026-09-12

- First stable Standard Core release, including bounded binary, stream and file transformations and security-focused plugin infrastructure.

[1.0.1]: https://github.com/Snyxex/PipeX/releases/tag/v1.0.1
[1.0.0]: https://github.com/Snyxex/PipeX/releases/tag/v1.0.0
