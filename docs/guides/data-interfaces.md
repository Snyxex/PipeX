# Binary, file and stream processing

| Controller | Use | Runtime considerations |
| --- | --- | --- |
| `engine.binary` | Values and buffers held in memory | Does not load native file bindings |
| `engine.file` | Files on disk | Uses Koffi-based native filesystem operations |
| `engine.stream` | Large streams, pipes, sockets | Uses Node.js backpressure and supports `AbortSignal` |

### Binary

```ts
const encoded = await engine.binary.run({ ok: true });
const decoded = await engine.binary.undo(encoded);
const serialized = engine.binary.pack({ ok: true });
const parsed = engine.binary.unpack<{ ok: boolean }>(serialized);
```

For data reconstructed after transport or storage, supply a trusted `expectedType` to `undo`; never trust unverified type metadata.

### Files

```ts
await engine.file.process('./data/source.bin', './data/source.px', './data');
await engine.file.reverse('./data/source.px', './data/restored.bin', './data');
```

Output is staged and atomically replaced. Paths are restricted to `allowedRoot`; create the parent directories first.

Use `await engine.file.verify(inputPath, allowedRoot)` to authenticate an encrypted file through the complete reverse pipeline and discard the recovered bytes. File operations accept an optional `onProgress` callback with bytes read, elapsed time, and the fraction read when the input size is known. Await the operation to confirm success.

The `pipex` command accepts a trusted JavaScript module that exports a configured `source` engine. Re-encryption and migration also use a `destination` engine. For batch migration, export `entries` as an array of `{ input, output }` objects. Paths are relative to the working directory unless absolute.

```sh
pipex verify --config ./pipex.mjs --root ./data ./data/archive.px
pipex reencrypt --config ./pipex.mjs --root ./data ./data/archive.px ./data/upgraded.px
pipex migrate --config ./pipex.mjs --root ./data --dry-run
```

Run `pipex migrate` with the same configuration to execute the plan. The dry run authenticates each input, checks target paths, and checks both pipeline configurations. Each command reports JSON on stdout and exits nonzero on failure. Submit pending entries again to resume. Successful outputs are committed individually. The same batch operation is available to applications as `migrateFiles(source, destination, entries, allowedRoot, { dryRun })`.

`signFile(input, privateKey, allowedRoot)` and `verifyFileSignature(input, signature, publicKey, allowedRoot)` accept ML-DSA or SLH-DSA key objects for post-quantum signatures. The key type selects the algorithm. The existing RSA key path reads and writes RSA-PSS signatures. Store the signature alongside the file and obtain the public key from a trusted source. See [file signatures](../security/threat-model.md#file-signatures) for the signed bytes and runtime requirements.

Use `sourceEngine.file.reencrypt(input, output, destinationEngine, allowedRoot, { signal })` to migrate an encrypted file to a new key or suite. Configure the source engine for decryption and the destination engine for encryption. PipeX streams decrypted bytes between the pipelines in memory and commits the new encrypted file when both finish. Use distinct source and destination paths. See the [rolling upgrade guide](../security/encryption-migration.md#rolling-out-post-quantum-encryption).

### Streams

```ts
import { createReadStream, createWriteStream } from 'node:fs';

const controller = new AbortController();
await engine.stream.pipe(
  createReadStream('./source.bin'),
  createWriteStream('./output.px'),
  false,
  { signal: controller.signal, timeoutMs: 30_000 },
);
```

The `reverse` argument is `true` when decoding. Serialization-only stream adapters are `engine.stream.pack()` and `engine.stream.unpack()`.

