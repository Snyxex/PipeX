import assert from 'node:assert/strict';
import { randomBytes, webcrypto } from 'node:crypto';
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { DataEngine, EncryptionPlugin, PostQuantumEncryptionPlugin, supportsPostQuantumEncryption } from '../../dist/index.mjs';

const classic = key => new DataEngine().use(new EncryptionPlugin({
  algorithm: 'aes-256-gcm', key, frameSizeBytes: 64, allowLegacyDecrypt: false,
}));

async function withPlaintext(run) {
  const root = await mkdtemp(join(tmpdir(), 'pipex-reencrypt-'));
  try {
    const plaintext = randomBytes(513);
    await writeFile(join(root, 'plain'), plaintext);
    await run(root, plaintext);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

for (const algorithm of ['classic', 'ML-KEM-768', 'MLKEM768-X25519']) {
  test(`re-encrypts a classic file atomically for a ${algorithm} recipient`, {
    skip: algorithm !== 'classic' && !supportsPostQuantumEncryption(algorithm),
  }, () => withPlaintext(async (root, plaintext) => {
    const older = classic(randomBytes(32));
    let writer;
    let reader;
    if (algorithm === 'classic') {
      writer = reader = classic(randomBytes(32));
    } else {
      const { publicKey, privateKey } = await webcrypto.subtle.generateKey(algorithm, false, ['encapsulateBits', 'decapsulateBits']);
      writer = new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, publicKey }));
      reader = new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, privateKey }));
    }

    await older.file.process(join(root, 'plain'), join(root, 'original'), root);
    const original = await readFile(join(root, 'original'));
    await older.file.reencrypt(join(root, 'original'), join(root, 'updated'), writer, root);
    await reader.file.verify(join(root, 'updated'), root);
    await reader.file.reverse(join(root, 'updated'), join(root, 'restored'), root);
    assert.deepEqual(await readFile(join(root, 'restored')), plaintext);
    assert.deepEqual(await readFile(join(root, 'original')), original);
    assert.notDeepEqual(await readFile(join(root, 'updated')), original);
  }));
}

test('reencryption preserves an existing destination when source authentication fails late', () => withPlaintext(async root => {
  const older = classic(randomBytes(32));
  const target = classic(randomBytes(32));
  await older.file.process(join(root, 'plain'), join(root, 'original'), root);
  const packet = await readFile(join(root, 'original'));
  await writeFile(join(root, 'original'), packet.subarray(0, -1));
  const existing = Buffer.from('keep this destination');
  await writeFile(join(root, 'updated'), existing);

  await assert.rejects(older.file.reencrypt(join(root, 'original'), join(root, 'updated'), target, root), /incomplete|truncated/);
  assert.deepEqual(await readFile(join(root, 'updated')), existing);
  assert.deepEqual((await readdir(root)).sort(), ['original', 'plain', 'updated']);
  await assert.rejects(older.file.reencrypt(join(root, 'original'), join(root, 'updated'), new DataEngine(), root), /framed encryption/);
}));
