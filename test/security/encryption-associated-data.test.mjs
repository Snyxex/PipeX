import assert from 'node:assert/strict';
import { randomBytes, webcrypto } from 'node:crypto';
import { Readable, Writable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import test from 'node:test';
import {
  EncryptionPlugin, KmsEncryptionPlugin, PostQuantumEncryptionPlugin, supportsPostQuantumEncryption,
} from '../../dist/index.mjs';

async function collect(plugin, mode, input) {
  const chunks = [];
  await pipeline(Readable.from([input]), plugin.createStream(mode), new Writable({
    write(chunk, _, done) { chunks.push(chunk); done(); },
  }));
  return Buffer.concat(chunks);
}

async function assertBinding(create, streaming = true) {
  const metadata = Buffer.from('tenant-a/document-42');
  const plaintext = Buffer.from('authenticated document');
  const mutable = Buffer.from(metadata);
  const sender = create(mutable);
  mutable.fill(0);
  const reader = create(metadata);
  const otherReader = create(Buffer.from('tenant-b/document-42'));
  const unboundReader = create();

  const encrypted = await sender.process(plaintext, {});
  assert.deepEqual(await reader.reverse(encrypted, {}), plaintext);
  await assert.rejects(otherReader.reverse(encrypted, {}), /authentication/i);
  await assert.rejects(unboundReader.reverse(encrypted, {}), /authentication/i);
  const unbound = await unboundReader.process(plaintext, {});
  await assert.rejects(reader.reverse(unbound, {}), /authentication/i);

  if (streaming) {
    const empty = await collect(sender, 'compress', Buffer.alloc(0));
    assert.deepEqual(await collect(reader, 'decompress', empty), Buffer.alloc(0));
    await assert.rejects(collect(otherReader, 'decompress', empty), /authentication/i);
    assert.deepEqual(await collect(reader, 'decompress', encrypted), plaintext);
  }
}

for (const algorithm of ['aes-256-gcm', 'chacha20-poly1305']) {
  test(`${algorithm} authenticates optional application context`, async () => {
    const key = randomBytes(32);
    await assertBinding(associatedData => new EncryptionPlugin({ algorithm, key, associatedData }));
  });
}

for (const algorithm of ['ML-KEM-768', 'MLKEM768-X25519']) {
  test(`${algorithm} authenticates optional application context`, { skip: !supportsPostQuantumEncryption(algorithm) }, async () => {
    const pair = await webcrypto.subtle.generateKey(algorithm, false, ['encapsulateBits', 'decapsulateBits']);
    await assertBinding(associatedData => new PostQuantumEncryptionPlugin({ algorithm, ...pair, associatedData }));
  });
}

test('KMS encryption authenticates optional application context', async () => {
  const kms = {
    async generateDataKey() {
      return { plaintext: Buffer.alloc(32, 0x5a), ciphertext: Buffer.from('test-envelope') };
    },
    async decrypt() { return Buffer.alloc(32, 0x5a); },
  };
  await assertBinding(associatedData => new KmsEncryptionPlugin({ kms, keyId: 'test-key', associatedData }), false);
});

test('associated data must be bytes within the supported size limit', () => {
  const options = { algorithm: 'aes-256-gcm', key: randomBytes(32) };
  assert.throws(() => new EncryptionPlugin({ ...options, associatedData: 'tenant-a' }), /associated data/i);
  assert.throws(() => new EncryptionPlugin({ ...options, associatedData: Buffer.alloc(65537) }), /associated data/i);
});
