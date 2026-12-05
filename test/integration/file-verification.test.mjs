import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { DataEngine, EncryptionPlugin, resolveEncryptionPlugin } from '../../dist/index.mjs';

test('verification authenticates a complete file and reports input progress without writing output', async () => {
  const root = await mkdtemp(join(tmpdir(), 'pipex-verify-'));
  try {
    const oldKey = randomBytes(32);
    const oldPlugin = new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: oldKey });
    const keys = new Map([
      ['previous', oldPlugin],
      ['current', new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: randomBytes(32) })],
    ]);
    const source = join(root, 'plain');
    const encrypted = join(root, 'encrypted');
    await writeFile(source, randomBytes(180_000));
    const writes = [];
    await new DataEngine().use(oldPlugin).file.process(source, encrypted, root, { onProgress: update => writes.push(update) });
    assert.equal(writes.at(-1).bytesRead, 180_000);
    const bytes = await readFile(encrypted);
    const reader = new DataEngine().use(await resolveEncryptionPlugin('previous', version => keys.get(version)));
    const progress = [];
    await reader.file.verify(encrypted, root, { onProgress: update => {
      progress.push(update);
      throw new Error('observer failure');
    } });
    assert.ok(progress.length > 1);
    assert.equal(progress.at(-1).bytesRead, bytes.length);
    assert.equal(progress.at(-1).totalBytes, bytes.length);
    assert.equal(progress.at(-1).fraction, 1);
    assert.ok(progress.at(-1).elapsedMs >= progress[0].elapsedMs);
    assert.deepEqual((await readdir(root)).sort(), ['encrypted', 'plain']);
    const wrong = new DataEngine().use(await resolveEncryptionPlugin('current', version => keys.get(version)));
    await assert.rejects(wrong.file.verify(encrypted, root), /authenticat/i);
    await assert.rejects(resolveEncryptionPlugin('missing', version => keys.get(version)), /key/i);
    await assert.rejects(reader.file.verify(encrypted, join(root, '..', 'missing-root')));
    const controller = new AbortController();
    await assert.rejects(reader.file.verify(encrypted, root, {
      signal: controller.signal, onProgress: () => controller.abort(),
    }), /abort/i);
    await writeFile(encrypted, bytes.subarray(0, -1));
    await assert.rejects(reader.file.verify(encrypted, root), /incomplete|truncated/);
    assert.deepEqual((await readdir(root)).sort(), ['encrypted', 'plain']);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
