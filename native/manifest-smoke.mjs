import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { DataEngine, PACKR, UNPACKR, isManifest } from '@snyxex/pipex';

const { encodeManifest, decodeManifest } = createRequire(import.meta.url)('../target/pipex_napi.node');
const budget = 1024 * 1024;
const engine = new DataEngine();
const data = { id: 7 };
const payload = Buffer.from(PACKR.pack(data));
const legacy = Buffer.from('de0003a95f5f70697065785f7601a7706c7567696e7390a2747300', 'hex');

assert.deepEqual(decodeManifest(legacy, budget), { plugins: [], ts: 0 });
assert.deepEqual(encodeManifest([], 0, budget), legacy);

for (const ts of [0, 127, 128, 255, 256, 65535, 65536, 2 ** 31, 2 ** 32 - 1, 2 ** 32, 1767225600000, Number.MAX_SAFE_INTEGER]) {
  for (const plugins of [[], ['example@1'], ['😀'.repeat(128)], Array(16).fill('x'), Array(256).fill('x')]) {
    const expected = { __pipex_v: 1, plugins, ts };
    const tsBytes = Buffer.from(PACKR.pack(expected));
    assert.deepEqual(decodeManifest(tsBytes, budget), { plugins, ts });

    const nativeBytes = encodeManifest(plugins, ts, budget);
    const decoded = UNPACKR.unpack(Buffer.from(nativeBytes));
    assert.ok(isManifest(decoded));
    assert.deepEqual(decoded, expected);
    assert.deepEqual(engine.binary.unpackWithManifest(Buffer.concat([nativeBytes, payload])),
      { manifest: expected, data });
    assert.deepEqual(encodeManifest(plugins, ts, nativeBytes.length), nativeBytes);
    assert.throws(() => encodeManifest(plugins, ts, nativeBytes.length - 1), /Size/);
    assert.throws(() => decodeManifest(nativeBytes, nativeBytes.length - 1), /Size/);
  }
}

for (const ts of [-1, 0.5, NaN, Infinity, 2 ** 53]) {
  assert.throws(() => encodeManifest([], ts, budget), /timestamp/);
}
assert.throws(() => encodeManifest(Array(257).fill('x'), 0, budget), /Shape/);
assert.throws(() => encodeManifest(['😀'.repeat(129)], 0, budget), /Shape/);
assert.throws(() => decodeManifest(legacy.subarray(0, -1), budget), /Incomplete/);
assert.throws(() => decodeManifest(Buffer.concat([legacy, payload]), budget), /Count/);
assert.throws(() => decodeManifest(Buffer.from(PACKR.pack({ __pipex_v: 1, plugins: [], ts: 0, extra: true })), budget), /Unsupported/);

console.log('Native manifest interoperability smoke passed');
