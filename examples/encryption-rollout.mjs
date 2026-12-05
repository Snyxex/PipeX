import assert from 'node:assert/strict';
import { randomBytes, webcrypto } from 'node:crypto';
import {
  DataEngine,
  EncryptionPlugin,
  PostQuantumEncryptionPlugin,
  inspectEncryptionEnvelope,
  supportsPostQuantumEncryption,
} from '@snyxex/pipex';

// Each recipient has trusted configuration. The application stores the key
// version alongside its encrypted record and chooses the reader from that version.
async function writeRecord(recipient, plaintext) {
  const keyVersion = recipient.activeKeyVersion;
  const { writer } = recipient.keys.get(keyVersion);
  return { keyVersion, result: await writer.binary.run(plaintext) };
}

async function readRecord(recipient, record) {
  const key = recipient.keys.get(record.keyVersion);
  if (!key) throw new Error('Unknown key version for this recipient');
  return key.reader.binary.undo(record.result, { expectedType: 'buffer' });
}

async function createPostQuantumKey(algorithm) {
  const { publicKey, privateKey } = await webcrypto.subtle.generateKey(
    algorithm, false, ['encapsulateBits', 'decapsulateBits'],
  );
  return {
    writer: new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, publicKey })),
    reader: new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, privateKey })),
  };
}

const plaintext = Buffer.from('PipeX rolling deployment example');

// Keys are generated for this example. Production uses the existing key for
// each legacy recipient and obtains recipient keys from trusted storage.
const classic = new DataEngine().use(new EncryptionPlugin({
  algorithm: 'aes-256-gcm',
  key: randomBytes(32),
  allowLegacyDecrypt: false,
}));
const classicRecipient = {
  activeKeyVersion: 'classic-v1',
  keys: new Map([['classic-v1', { writer: classic, reader: classic }]]),
};
const classicRecord = await writeRecord(classicRecipient, plaintext);
assert.equal(inspectEncryptionEnvelope(classicRecord.result.data)?.format, 'PXAE');
assert.deepEqual(await readRecord(classicRecipient, classicRecord), plaintext);
console.log('Classic recipient still exchanges PXAE data.');

for (const algorithm of ['ML-KEM-512', 'ML-KEM-768', 'ML-KEM-1024', 'MLKEM768-X25519']) {
  if (!supportsPostQuantumEncryption(algorithm)) {
    console.log(`${algorithm} is unavailable on this runtime.`);
    continue;
  }
  const recipient = {
    activeKeyVersion: 'v1',
    keys: new Map([['v1', await createPostQuantumKey(algorithm)]]),
  };
  const earlier = await writeRecord(recipient, plaintext);

  // Keep the earlier reader until all records using that key are migrated.
  recipient.keys.set('v2', await createPostQuantumKey(algorithm));
  recipient.activeKeyVersion = 'v2';
  const latest = await writeRecord(recipient, plaintext);

  assert.equal(earlier.keyVersion, 'v1');
  assert.equal(latest.keyVersion, 'v2');
  assert.deepEqual(inspectEncryptionEnvelope(latest.result.data), { format: 'PXKQ', version: 1, algorithm });
  assert.deepEqual(await readRecord(recipient, earlier), plaintext);
  assert.deepEqual(await readRecord(recipient, latest), plaintext);
  await assert.rejects(readRecord(recipient, { ...earlier, keyVersion: 'unknown' }), /Unknown key version/);
  console.log(`${algorithm} reads records from before and after key rotation.`);
}
