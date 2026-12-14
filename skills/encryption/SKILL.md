---
name: encryption
description: Apply authenticated encryption and manage keys safely.
---
# encryption

Use this skill when the task matches the description.

## Instructions
Use EncryptionPlugin from '@snyxex/pipex'; README demonstrates { algorithm: 'aes-256-gcm', key: randomBytes(32) }. Never hardcode or log keys. Stream encryption uses framed versioned PXAE format; authenticated final frame detects truncation, sequence numbers detect reorder/duplicate. The v4 writer does not emit legacy format; review docs/security/encryption-migration.md before migrations. Consider allowLegacyDecrypt: false after migration. Verify authentication failure and cancellation.

## PipeX 1.1 usage

Use `PostQuantumEncryptionPlugin` with `ML-KEM-768` for pure post-quantum encapsulation or `MLKEM768-X25519` for hybrid X-Wing. Check `supportsPostQuantumEncryption(algorithm)` before configuring the suite. Supply a trusted recipient WebCrypto public key to encrypt or its private key to decrypt. Treat `inspectEncryptionEnvelope(data)` as diagnostics and select keys and algorithms through trusted application configuration. Use identical `associatedData` bytes on write and read to bind ciphertext to application context.

The plugin also accepts `ML-KEM-512` and `ML-KEM-1024`. Choose the same suite on both sides.

Call `signFile(input, privateKey, allowedRoot)` and `verifyFileSignature(input, signature, publicKey, allowedRoot)` with ML-DSA or SLH-DSA key objects for post-quantum file signatures. RSA key objects preserve RSA-PSS compatibility. Retrieve the verifier key from a trusted source. See [file signatures](../../docs/security/threat-model.md#file-signatures).

Set `requirePostQuantum: true` in the engine security options for payloads and pass `{ requirePostQuantum: true }` separately to signature operations when required. Put the built-in PQ encryption plugin last in the forward pipeline. Test that a classic packet or RSA key is rejected in its respective strict mode.

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
