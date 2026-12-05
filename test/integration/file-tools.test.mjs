import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash, generateKeyPairSync, randomBytes, verify } from 'node:crypto';
import { mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { DataEngine, EncryptionPlugin, signFile, verifyFileSignature } from '../../dist/index.mjs';

const cli = fileURLToPath(new URL('../../dist/cli.mjs', import.meta.url));
const run = promisify(execFile);
const [nodeMajor, nodeMinor] = process.versions.node.split('.').map(Number);

for (const algorithm of ['ml-dsa-44', 'ml-dsa-65', 'ml-dsa-87', 'slh-dsa-sha2-128s', 'slh-dsa-shake-256f']) {
  test(`${algorithm} signs and verifies a detached PipeX file digest`, {
    skip: process.env.PIPEX_REQUIRE_POST_QUANTUM !== '1' && (nodeMajor < 24 || (nodeMajor === 24 && nodeMinor < 8)),
  }, async () => {
    const root = await mkdtemp(join(tmpdir(), 'pipex-pq-signature-'));
    try {
      const input = join(root, 'input');
      const { publicKey, privateKey } = generateKeyPairSync(algorithm);
      const data = randomBytes(160_000);
      await writeFile(input, data);
      const signature = await signFile(input, privateKey, root, { requirePostQuantum: true });
      assert.equal(await verifyFileSignature(input, signature, publicKey, root, { requirePostQuantum: true }), true);
      assert.equal(verify(null, createHash('sha512').update(data).digest(), {
        key: publicKey, context: Buffer.from('PipeX detached file signature v1 SHA-512'),
      }, signature), true);
      await writeFile(input, data.subarray(0, -1));
      assert.equal(await verifyFileSignature(input, signature, publicKey, root), false);
    } finally { await rm(root, { recursive: true, force: true }); }
  });
}

test('CLI verifies and migrates an encrypted file with a read-only dry run', async () => {
  const root = await mkdtemp(join(tmpdir(), 'pipex-cli-'));
  try {
    const config = join(root, 'config.mjs');
    const plain = join(root, 'plain');
    const input = join(root, 'input');
    const output = join(root, 'output');
    const key = randomBytes(32);
    await writeFile(plain, 'hello PipeX');
    await new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key })).file.process(plain, input, root);
    const api = new URL('../../dist/index.mjs', import.meta.url).href;
    await writeFile(config, `
      import { DataEngine, EncryptionPlugin } from ${JSON.stringify(api)};
      const make = key => new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key }));
      export const source = make(Buffer.from(${JSON.stringify(key.toString('hex'))}, 'hex'));
      export const destination = make(Buffer.alloc(32, 7));
      export const entries = ${JSON.stringify([{ input, output }])};
    `);
    const call = (command, ...args) => run(process.execPath, [cli, command, '--config', config, '--root', root, ...args]);
    assert.equal(JSON.parse((await call('verify', input)).stdout).status, 'verified');
    assert.equal(JSON.parse((await call('migrate', '--dry-run')).stdout)[0].status, 'ready');
    assert.ok(!(await readdir(root)).includes('output'));
    assert.equal(JSON.parse((await call('reencrypt', input, output)).stdout)[0].status, 'migrated');
    await new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: Buffer.alloc(32, 7) })).file.verify(output, root);
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('detached signatures verify the original file and reject changed bytes', async () => {
  const root = await mkdtemp(join(tmpdir(), 'pipex-signature-'));
  try {
    const input = join(root, 'input');
    const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
    await writeFile(input, 'published content');
    const signature = await signFile(input, privateKey, root);
    await assert.rejects(signFile(input, privateKey, root, { requirePostQuantum: true }), /Post-quantum signing key required/);
    await assert.rejects(verifyFileSignature(input, signature, publicKey, root, { requirePostQuantum: true }), /Post-quantum verification key required/);
    assert.equal(await verifyFileSignature(input, signature, publicKey, root), true);
    await writeFile(input, 'changed content');
    assert.equal(await verifyFileSignature(input, signature, publicKey, root), false);
  } finally { await rm(root, { recursive: true, force: true }); }
});
