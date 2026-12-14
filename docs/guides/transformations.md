# Transformation guides

### Compression

```ts
import { DataEngine, CompressionPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(new CompressionPlugin({ type: 'brotli', level: 5 }));
const result = await engine.binary.run('Repeated application data');
console.log(await engine.binary.undo<string>(result));
```

Choose `gzip`, `brotli`, `zstd`, or `none`. Use `supportsZstdCompression()` before enabling Zstandard for a deployment. Zstandard requires Node.js 24.22+ on the 24 line or 26.10+ on the 26 line.

For data with shared patterns, supply a Zstandard `dictionary` as a Buffer of up to 1 MiB. Keep the dictionary version with application metadata and supply the matching bytes when decompressing.

### Encryption

```ts
import { randomBytes } from 'node:crypto';
import { DataEngine, EncryptionPlugin } from '@snyxex/pipex';

// Demonstration only: retain this key securely to decrypt persisted data.
const key = randomBytes(32);
const engine = new DataEngine().use(new EncryptionPlugin({
  algorithm: 'aes-256-gcm',
  key,
  allowLegacyDecrypt: false,
}));

const encrypted = await engine.binary.run('confidential');
const plaintext = await engine.binary.undo<string>(encrypted);
console.log(plaintext);
```

Alternative algorithm: `chacha20-poly1305`. Both require a 32-byte key.

### Hashing / HMAC integrity

```ts
import { DataEngine, HashingPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(new HashingPlugin({
  algorithm: 'sha256',
  secret: process.env.PIPEX_HMAC_SECRET ?? (() => { throw new Error('Missing HMAC key'); })(),
}));

const signed = await engine.binary.run('message');
const verified = await engine.binary.undo<string>(signed);
console.log(verified);
```

`HashingPlugin` **appends a keyed HMAC** and verifies it during reversal. It is not a standalone, one-way digest API. The secret must contain at least 16 characters; use a high-entropy secret in production.

### Combined reversible pipeline

```ts
import { randomBytes } from 'node:crypto';
import { DataEngine, CompressionPlugin, EncryptionPlugin, HashingPlugin } from '@snyxex/pipex';

const encryptionKey = randomBytes(32);
const hmacSecret = randomBytes(32).toString('hex');
const engine = new DataEngine()
  .use(new CompressionPlugin({ type: 'gzip', level: 6 }))
  .use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: encryptionKey }))
  .use(new HashingPlugin({ algorithm: 'sha512', secret: hmacSecret }));

const result = await engine.binary.run({ event: 'example' });
const restored = await engine.binary.undo<{ event: string }>(result);
console.log(restored);
```

Keep keys outside code and configuration repositories. The HMAC in this example is an optional additional integrity layer; authenticated encryption already authenticates encrypted data.

