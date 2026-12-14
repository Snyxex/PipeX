---
name: transport-integration
description: Integrate PipeX into HTTP, RPC, CLI and SDK transports.
---
# transport integration

Use this skill when the task matches the description.

## Instructions
PipeX transforms data; it does not provide a network protocol, authentication, HTTP server, RPC transport or durable delivery. Choose binary.run/undo for in-memory payload transformations; pack/unpack only serialize. Transport must define framing, metadata trust boundaries, max payload sizes, backpressure, authentication and retry policy. Use trusted expectedType on binary.undo for received results. Test interoperability and malformed remote input.

## Required post-quantum transport

For Node TLS, apply `postQuantumTlsOptions({ requirePostQuantumAuthentication: true })` to both endpoints to require hybrid key exchange and ML-DSA handshake signatures. Configure trust and compatible certificates separately. Apply corresponding policies to each proxy hop. Test that classical-only peers are rejected. Enable `requirePostQuantum: true` on the PipeX engine for the payload and on file signature operations when PQ signing is mandatory. See [the security guide](../../docs/security/threat-model.md#requiring-post-quantum-protection).

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
