import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { Readable, Writable } from 'node:stream';
import test from 'node:test';
import * as zlib from 'node:zlib';
import { CompressionPlugin, DataEngine, supportsZstdCompression } from '../../dist/index.mjs';

const [major, minor] = process.versions.node.split('.').map(Number);
const available = (major === 24 && minor >= 22) || (major === 26 && minor >= 10) || major > 26;
const input = Buffer.from('Zstandard keeps repeated values compact. '.repeat(60));

test('Zstandard dictionaries work for binary data and fragmented streams', { skip: !available }, async () => {
  const dictionary = randomBytes(8192);
  const payload = dictionary.subarray(4096, 6144);
  const engine = new DataEngine().use(new CompressionPlugin({ type: 'zstd', dictionary }));
  const withoutDictionary = new DataEngine().use(new CompressionPlugin({ type: 'zstd' }));
  const packet = await engine.binary.run(payload);
  assert.ok(packet.data.length < (await withoutDictionary.binary.run(payload)).data.length);
  assert.deepEqual(await engine.binary.undo(packet, { expectedType: 'buffer' }), payload);
  await assert.rejects(withoutDictionary.binary.undo(packet, { expectedType: 'buffer' }));
  const compressed = await collect(engine, [payload]);
  assert.deepEqual(await collect(engine, [...compressed].map(byte => Buffer.from([byte])), true), payload);
});

async function collect(engine, chunks, reverse = false) {
  const output = [];
  await engine.stream.pipe(Readable.from(chunks), new Writable({
    highWaterMark: 1,
    write(chunk, _, done) { output.push(chunk); setImmediate(done); },
  }), reverse);
  return Buffer.concat(output);
}

test('Zstandard checks runtime support and validates levels', () => {
  assert.equal(supportsZstdCompression(), available);
  if (!available) {
    assert.throws(() => new CompressionPlugin({ type: 'zstd' }), /unsupported algorithm/i);
    return;
  }
  assert.doesNotThrow(() => new CompressionPlugin({ type: 'zstd', level: 3 }));
  assert.throws(() => new CompressionPlugin({ type: 'zstd', level: 23 }));
});

test('Zstandard binary and fragmented streams share a stable codec byte', { skip: !available }, async () => {
  const writer = new DataEngine().use(new CompressionPlugin({ type: 'zstd', level: 3 }));
  const reader = new DataEngine().use(new CompressionPlugin({ type: 'gzip' }));
  const packet = await writer.binary.run(input);
  assert.equal(packet.data[0], 3);
  assert.deepEqual(zlib.zstdDecompressSync(packet.data.subarray(1)), input);
  assert.deepEqual(await reader.binary.undo(packet, { expectedType: 'buffer' }), input);
  const chunks = [...packet.data].map(byte => Buffer.from([byte]));
  assert.deepEqual(await collect(reader, chunks, true), input);
  const streamed = await collect(writer, [input]);
  assert.deepEqual(await reader.binary.undo({ ...packet, data: streamed }, { expectedType: 'buffer' }), input);
  assert.deepEqual(await collect(reader, [await collect(writer, [])], true), Buffer.alloc(0));
});

test('Zstandard rejects truncated frames and enforces the decompressed byte limit', { skip: !available, timeout: 5000 }, async () => {
  const writer = new DataEngine().use(new CompressionPlugin({ type: 'zstd' }));
  const bounded = new DataEngine({ maxOutputBytes: 256 }).use(new CompressionPlugin({ type: 'zstd' }));
  const packet = await writer.binary.run(input);
  await assert.rejects(bounded.binary.undo(packet, { expectedType: 'buffer' }));
  await assert.rejects(collect(bounded, [packet.data], true));
  const truncated = packet.data.subarray(0, -1);
  await assert.rejects(writer.binary.undo({ ...packet, data: truncated }, { expectedType: 'buffer' }));
  await assert.rejects(collect(writer, [truncated], true));
});
