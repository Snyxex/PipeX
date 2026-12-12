import assert from 'node:assert/strict';
import { Readable, Writable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { test } from 'node:test';
import { DataEngine, PACKR, isManifest } from '@snyxex/pipex';

// Historical writer bytes (msgpackr 1.12.1), also used by audit-parser.test.mjs.
const legacyHeader = Buffer.from('de0003a95f5f70697065785f7601a7706c7567696e7390a2747300', 'hex');
const header = (overrides = {}) => ({ __pipex_v: 1, plugins: [], ts: 0, ...overrides });
const frame = value => Buffer.from(PACKR.pack(value));
const wire = (...values) => Buffer.concat(values.map(frame));

async function unpackStream(bytes, engine = new DataEngine()) {
  const values = [];
  const manifests = [];
  engine.on('manifest', manifest => manifests.push(manifest));
  await pipeline(
    Readable.from(Array.from(bytes, byte => Buffer.from([byte]))),
    engine.stream.unpack(),
    new Writable({ objectMode: true, write(value, _encoding, done) { values.push(value); done(); } }),
  );
  return { values, manifests };
}

test('manifest shape: exact version, safe nonnegative integer timestamp and UTF-16 plugin bounds', () => {
  for (const ts of [0, 1, Number.MAX_SAFE_INTEGER]) assert.equal(isManifest(header({ ts })), true);
  for (const ts of [-1, 0.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1, '0', null]) {
    assert.equal(isManifest(header({ ts })), false);
  }
  for (const version of [0, 2, '1', null]) assert.equal(isManifest(header({ __pipex_v: version })), false);
  assert.equal(isManifest(header({ plugins: Array(256).fill('x') })), true);
  assert.equal(isManifest(header({ plugins: Array(257).fill('x') })), false);
  assert.equal(isManifest(header({ plugins: ['😀'.repeat(128)] })), true);
  assert.equal(isManifest(header({ plugins: ['😀'.repeat(129)] })), false);
  assert.equal(isManifest(header({ plugins: [1] })), false);
  assert.equal(isManifest(header({ plugins: 'x' })), false);
  assert.equal(isManifest({ ...header(), extra: true }), true);
  assert.equal(isManifest(null), false);
});

test('legacy manifest and payload decode in binary and fragmented stream paths', async () => {
  const value = { id: 7 };
  const bytes = Buffer.concat([legacyHeader, frame(value)]);
  assert.deepEqual(new DataEngine().binary.unpackWithManifest(bytes), { manifest: header(), data: value });
  assert.deepEqual(await unpackStream(bytes), { values: [value], manifests: [header()] });
});

test('binary manifest writer emits a timestamp in milliseconds and exactly two frames', () => {
  const engine = new DataEngine();
  const value = { id: 7 };
  const before = Date.now();
  const bytes = engine.binary.packWithManifest(value);
  const after = Date.now();
  const result = engine.binary.unpackWithManifest(bytes);
  assert.equal(result.manifest.__pipex_v, 1);
  assert.deepEqual(result.manifest.plugins, []);
  assert.ok(Number.isSafeInteger(result.manifest.ts));
  assert.ok(result.manifest.ts >= before && result.manifest.ts <= after);
  assert.deepEqual(result.data, value);
  assert.throws(() => engine.binary.unpackWithManifest(frame(header())), /fewer than 2 frames/);
  assert.throws(() => engine.binary.unpackWithManifest(wire(header(), value, value)), /frame count/i);
  assert.throws(() => engine.binary.unpackWithManifest(wire(header({ ts: -1 }), value)), /not a PipeXManifest/);
});

test('binary inspection accepts nonempty plugin metadata, stream serialization rejects it', async () => {
  const manifest = header({ plugins: ['example@1'] });
  const value = { id: 7 };
  const bytes = wire(manifest, value);
  assert.deepEqual(new DataEngine().binary.unpackWithManifest(bytes), { manifest, data: value });
  await assert.rejects(unpackStream(bytes), /Manifest plugin chain does not match/);
});

test('stream extraction considers only the first decoded frame', async () => {
  const value = { id: 7 };
  const second = header({ ts: 2 });
  assert.deepEqual(await unpackStream(wire(value, second)), { values: [value, second], manifests: [] });
  assert.deepEqual(await unpackStream(wire(header(), second)), { values: [second], manifests: [header()] });
  const malformed = header({ ts: -1 });
  assert.deepEqual(await unpackStream(wire(malformed, value)), { values: [malformed, value], manifests: [] });
});

test('stream writer emits a manifest even for empty input', async () => {
  const chunks = [];
  const engine = new DataEngine();
  const before = Date.now();
  await pipeline(Readable.from([]), engine.stream.pack(),
    new Writable({ write(chunk, _encoding, done) { chunks.push(chunk); done(); } }));
  const after = Date.now();
  const result = await unpackStream(Buffer.concat(chunks));
  assert.deepEqual(result.values, []);
  assert.equal(result.manifests.length, 1);
  assert.equal(result.manifests[0].__pipex_v, 1);
  assert.deepEqual(result.manifests[0].plugins, []);
  assert.ok(result.manifests[0].ts >= before && result.manifests[0].ts <= after);
});
