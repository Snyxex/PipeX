---
name: configuration
description: Build config-driven pipelines with registered plugins.
---
# configuration

Use this skill when the task matches the description.

## Instructions
Use await DataEngine.fromConfig({ limits, logger, auditLogger, plugins:[{name:'compression',options:{type:'brotli',level:5}}] }). Built-in names: compression, encryption, hashing, benchmark, worker-pool, validation, kms-encryption. Register custom classes via DataEngine.registerPlugin(name, Class) before fromConfig. Options with Zod schemas, keys or KMS provider instances must be supplied programmatically. engine.pipeline and engine.plugins are immutable snapshots; do not mutate during active operations.

## PipeX 1.1 usage

The built-in `post-quantum-encryption` registration accepts programmatic options including WebCrypto keys. Use `engine.preflight({ target, reverse, requireNativeStreaming })` to validate declared pipeline capabilities before running an operation.

Require post-quantum payloads with `DataEngine.fromConfig({ requirePostQuantum: true, plugins })` or `new DataEngine(limits, { requirePostQuantum: true })`. Configure the built-in PQ plugin last. Keep serialization-only operations and failure sinks on separate compatible engines where needed.

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
