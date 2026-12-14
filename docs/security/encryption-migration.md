# Encryption v4 migration

`EncryptionPlugin` v4 introduces the versioned `PXAE` authenticated-frame
format. `KmsEncryptionPlugin` v2 similarly introduces the versioned `PXKM`
envelope. Both changes alter newly written ciphertext and are semver-major at
the plugin/data-format boundary.

## Why the format changed

The old encryption packet stored one algorithm byte, IV, authentication tag,
and ciphertext. A stream therefore had to buffer the complete input or output,
and its header was not authenticated. The old KMS envelope likewise lacked a
version and did not authenticate its length and key-envelope metadata.

The new formats provide:

- explicit magic, format version, algorithm, and bounded lengths;
- authenticated headers and metadata;
- a random 128-bit salt and HKDF-SHA256-derived key per `PXAE` stream;
- a deterministic nonce derived from the frame sequence under that per-stream
  key;
- independently authenticated data frames and an authenticated final frame;
- rejection of reordered, duplicated, trailing, and truncated frames.

`maxFrameBytes` includes the 13-byte frame header and 16-byte authentication
tag. The default plaintext frame size is 64 KiB and is automatically reduced
when the configured frame limit is smaller. `maxFrames`, aggregate input, and
aggregate output limits are checked before frame allocation and cryptography.

## Rolling migration

1. Deploy modern readers with an **explicit** `allowLegacyDecrypt: true` only in the controlled migration environment. If omitted, the binary API rejects v3 while the stream and file APIs retain their historical v3 reader.
2. New writes immediately use `PXAE` or `PXKM`; no legacy ciphertext is emitted.
3. Re-encrypt retained legacy records by decrypting them with the migration
   reader and writing them again with the current plugin.
4. After all retained ciphertext has been migrated, set
   `allowLegacyDecrypt: false` on both encryption plugin types.

Legacy stream decryption is compatibility-only and still buffers the complete
legacy packet up to the configured aggregate limit. Disable it after migration
to guarantee framed, bounded-memory decryption for every accepted stream.

Do not infer whole-message success from receiving the first plaintext frame.
Every emitted frame has passed its own authentication, but the operation is
complete only when the authenticated final frame and stream completion succeed.

## Rolling out post-quantum encryption

1. Keep the existing plugin chain, keys, and write settings for recipients running older PipeX releases that support `PXAE` or `PXKM`. For a peer that only reads the unversioned v3 format, keep its existing writer until that peer is upgraded.
2. Deploy the new reader and provision recipient keys for its chosen suite. Use `ML-KEM-512`, `ML-KEM-768`, or `ML-KEM-1024` for pure post-quantum key encapsulation or `MLKEM768-X25519` for hybrid X-Wing. Confirm the recipient's PipeX version and runtime support its suite before enabling writes.
3. Use trusted per-recipient application configuration to select the write mode. A recipient without PQ support continues receiving its existing format. A PQ recipient requires the configured suite on read. Reject unexpected formats and keep the mode fixed when an operation fails.
4. Retain the reader and key for each format you still store. When rotating keys, track the key version in trusted application metadata and keep older decryption keys available until their records have been migrated.

Existing PipeX versions can continue exchanging their original ciphertext with upgraded clients. Reading a new `PXKQ` message requires a PQ-capable reader configured for its suite.

To migrate to the mandatory PQ policy, keep the old reader on an engine configured for its original format. Enable `requirePostQuantum: true` on the destination engine and place `PostQuantumEncryptionPlugin` last. After the recipients and stored files have been migrated, enable the policy on their readers as well. A classic reader with the mandatory policy enabled rejects the source pipeline before it can read old ciphertext.

For stored files, configure a source engine with the original plugin chain and decryption key, and a destination engine with the new chain and encryption key. Run `await sourceEngine.file.reencrypt(sourcePath, destinationPath, destinationEngine, allowedRoot)` to stream between those chains. Keep both paths under the allowed root and use distinct files. PipeX stages encrypted output and replaces the destination only after both operations succeed.

The [executable example](../../examples/encryption-rollout.mjs) demonstrates classic and PQ recipients in the same process, explicit key-version routing, and decryption of records written before and after rotation. Build the project and run `npm run test:examples`. The example exercises every PQ suite supported by its Node.js runtime.
