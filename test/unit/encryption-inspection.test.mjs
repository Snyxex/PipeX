import assert from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { DataEngine, KmsEncryptionPlugin, inspectEncryptionEnvelope, supportsPostQuantumEncryption } from '../../dist/index.mjs';
import * as encryption from '../../dist/encryption.mjs';

const fixtures = JSON.parse(await readFile(new URL('../fixtures/encryption-compatibility.json', import.meta.url), 'utf8'));

test('PQ runtime support is exposed at both entry points and matches WebCrypto', () => {
  assert.equal(encryption.supportsPostQuantumEncryption, supportsPostQuantumEncryption);
  const { subtle } = webcrypto;
  for (const algorithm of ['ML-KEM-768', 'MLKEM768-X25519']) {
    const supported = subtle.constructor.supports?.('encapsulateBits', algorithm) === true
      && subtle.constructor.supports?.('decapsulateBits', algorithm) === true;
    assert.equal(supportsPostQuantumEncryption(algorithm), supported);
  }
  assert.equal(supportsPostQuantumEncryption('unknown'), false);
});

test('recognizes classic and PQ ciphertext from either entry point without using keys', () => {
  assert.equal(encryption.inspectEncryptionEnvelope, inspectEncryptionEnvelope);
  for (const [algorithm, packet] of Object.entries(fixtures.pxae.packets)) {
    assert.deepEqual(inspectEncryptionEnvelope(Buffer.from(packet, 'base64')), { format: 'PXAE', version: 1, algorithm });
  }
  for (const [algorithm, { packet }] of Object.entries(fixtures.pxkq.packets)) {
    const bytes = Buffer.from(packet, 'base64');
    const padded = new Uint8Array(bytes.length + 2);
    padded.set(bytes, 1);
    assert.deepEqual(inspectEncryptionEnvelope(padded.subarray(1, -1)), { format: 'PXKQ', version: 1, algorithm });
  }
});

test('recognizes a framed KMS envelope without contacting the provider', async () => {
  const kms = {
    async generateDataKey() {
      return { plaintext: Buffer.alloc(32, 0x42), ciphertext: Buffer.from('wrapped-test-key') };
    },
  };
  const { data } = await new DataEngine().use(new KmsEncryptionPlugin({ keyId: 'inspection-test', kms })).binary.run(Buffer.from('payload'));
  const expected = { format: 'PXKM', version: 1, algorithm: 'aes-256-gcm' };
  assert.deepEqual(inspectEncryptionEnvelope(data), expected);
  assert.deepEqual(inspectEncryptionEnvelope(data.subarray(0, 28)), expected);
  assert.equal(inspectEncryptionEnvelope(data.subarray(0, 27)), undefined);
  const invalidFlags = Buffer.from(data);
  invalidFlags[7] = 1;
  assert.equal(inspectEncryptionEnvelope(invalidFlags), undefined);
});

test('incomplete and unknown headers return undefined', () => {
  assert.equal(inspectEncryptionEnvelope(Buffer.alloc(0)), undefined);
  assert.equal(inspectEncryptionEnvelope(Buffer.from('plain data')), undefined);
  assert.equal(inspectEncryptionEnvelope(Buffer.from(fixtures.pxae.packets['aes-256-gcm'], 'base64').subarray(0, 27)), undefined);
  const data = Buffer.from(fixtures.pxkq.packets['ML-KEM-768'].packet, 'base64');
  assert.equal(inspectEncryptionEnvelope(data.subarray(0, 1093)), undefined);
  for (const offset of [4, 5]) {
    const unsupported = Buffer.from(data);
    unsupported[offset] = 255;
    assert.equal(inspectEncryptionEnvelope(unsupported), undefined);
  }
});
