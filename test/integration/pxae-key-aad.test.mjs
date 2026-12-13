import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { hkdfSync, createHash } from 'node:crypto';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';

// Compile the checked-in internal reader without publishing its private helpers.
const out = await mkdtemp(join(tmpdir(), 'pipex-pxae-'));
after(() => rm(out, { recursive: true, force: true }));
execFileSync(process.execPath, ['node_modules/typescript/bin/tsc', '--ignoreConfig', '--target', 'ES2022',
  '--module', 'NodeNext', '--types', 'node', '--skipLibCheck', '--rootDir', 'src', '--outDir', out,
  'src/plugin/encryptionFormat.ts']);
const { decryptBuffer } = await import(pathToFileURL(join(out, 'plugin/encryptionFormat.js')));
const { digestAssociatedData, bindAssociatedData } = await import(pathToFileURL(join(out, 'plugin/associatedData.js')));
const fixture = await readFile(new URL('../fixtures/pxae-key-aad.txt', import.meta.url), 'utf8');
const master = Buffer.from(Array.from({ length: 32 }, (_, i) => i));
const binary = Buffer.of(0, 255, 65);

function contextBytes(profile) {
  if (profile === 'absent') return undefined;
  if (profile === 'empty') return Buffer.alloc(0);
  const id = Number(profile.slice('suite'.length));
  return Buffer.concat([Buffer.of(80, 88, 75, 81, 1, id), Buffer.alloc([1088, 1120, 768, 1568][id - 1], id)]);
}

for (const line of fixture.trim().split('\n').slice(1)) {
  const [algorithm, profile, aad, derivedKey, digest, dataAAD, finalAAD, wire] = line.split('|');
  test(`PXAE v1 key and AAD: ${algorithm}/${profile}/${aad}`, () => {
    const packet = Buffer.from(wire, 'hex');
    const header = packet.subarray(0, 28);
    const keyContext = contextBytes(profile);
    const raw = { absent: undefined, empty: Buffer.alloc(0), binary, max: Buffer.alloc(65536, 165) }[aad];
    const binding = digestAssociatedData(raw);
    assert.equal(binding?.toString('hex') ?? '-', digest);
    const authenticated = bindAssociatedData(header, binding);
    for (const [offset, expected] of [[28, dataAAD], [60, finalAAD]]) {
      assert.equal(Buffer.concat([authenticated, packet.subarray(offset, offset + 13)]).toString('hex'), expected);
    }
    const info = [Buffer.from('PipeX AEAD framed v1:' + algorithm)];
    if (keyContext !== undefined) info.push(Buffer.of(0), createHash('sha512').update(keyContext).digest());
    const key = Buffer.from(hkdfSync('sha256', master, header.subarray(12), Buffer.concat(info), 32));
    assert.ok(key.equals(Buffer.from(derivedKey, 'hex')));
    const options = { key: master, algorithm, keyContext, associatedDataBinding: binding };
    assert.deepEqual(decryptBuffer(packet, options), binary);
    const other = { ...options, algorithm: algorithm === 'aes-256-gcm' ? 'chacha20-poly1305' : 'aes-256-gcm' };
    if (keyContext === undefined) assert.deepEqual(decryptBuffer(packet, other), binary);
    else assert.throws(() => decryptBuffer(packet, other), { code: 'ENCRYPTION_AUTHENTICATION_FAILED' });
    assert.throws(() => decryptBuffer(packet, { ...options, key: master.subarray(1) }), { code: 'INVALID_ENCRYPTION_KEY' });
  });
}

test('PXAE associated data bounds, typed-array view and configuration snapshot', () => {
  const backing = Uint8Array.of(1, 0, 255, 65, 2);
  const digest = digestAssociatedData(backing.subarray(1, 4));
  backing.fill(0);
  assert.deepEqual(digest, digestAssociatedData(binary));
  for (const invalid of [Buffer.alloc(65537), 'bytes']) {
    assert.throws(() => digestAssociatedData(invalid), { code: 'ENCRYPTION_ERROR' });
  }
});
