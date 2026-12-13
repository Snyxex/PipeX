import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CompressionPlugin, DataEngine, supportsZstdCompression } from '@snyxex/pipex';

// Node's binary CompressionPlugin output for ASCII a at its default level.
const frame = Buffer.from('0328b52ffd2401090000615b6e8ca9', 'hex');
const options = { skip: !supportsZstdCompression() };
function reverse(packet, maxInputBytes = packet.length, maxOutputBytes = 8) {
  const limits = new DataEngine({ maxInputBytes, maxOutputBytes }).limits;
  return new CompressionPlugin({ type: 'zstd' }).reverse(packet, { requestId: 'zstd-contract', metadata: {}, limits });
}

test('binary Zstandard distinguishes ignored suffixes from a truncated next frame', options, async () => {
  for (const suffix of ['', '00', '01', '0001', '28', '28b5', 'ff', 'ffffffff']) {
    assert.deepEqual(await reverse(Buffer.concat([frame, Buffer.from(suffix, 'hex')])), Buffer.from('a'));
  }
  await assert.rejects(reverse(Buffer.concat([frame, Buffer.from('28b52ffd', 'hex')])), { code: 'Z_BUF_ERROR' });
  await assert.rejects(reverse(frame.subarray(0, -1)), { code: 'Z_BUF_ERROR' });
});

test('binary Zstandard charges concatenated output and the entire framed input', options, async () => {
  const pair = Buffer.concat([frame, frame.subarray(1)]);
  assert.deepEqual(await reverse(pair, pair.length, 2), Buffer.from('aa'));
  await assert.rejects(reverse(pair, pair.length, 1));
  await assert.rejects(reverse(pair, pair.length - 1, 2));
});

test('binary Zstandard checks the checksum and the 23-bit window limit', options, async () => {
  const corrupt = Buffer.from(frame);
  corrupt[corrupt.length - 1] ^= 1;
  await assert.rejects(reverse(corrupt), { code: 'ZSTD_error_checksum_wrong' });
  assert.deepEqual(await reverse(Buffer.from('0328b52ffd0068010000', 'hex')), Buffer.alloc(0));
  await assert.rejects(reverse(Buffer.from('0328b52ffd0070010000', 'hex')), { code: 'ZSTD_error_frameParameter_windowTooLarge' });
});

test('binary Zstandard recognizes data and skippable magic only at a frame boundary', options, async () => {
  const skip = Buffer.from('5f2a4d180200000028b5', 'hex');
  const body = frame.subarray(1);
  const packet = (...parts) => Buffer.concat([Buffer.of(3), ...parts]);
  assert.deepEqual(await reverse(packet(skip)), Buffer.alloc(0));
  assert.deepEqual(await reverse(packet(skip, body, skip, body, skip)), Buffer.from('aa'));
  assert.deepEqual(await reverse(packet(body, Buffer.of(0), body)), Buffer.from('a'));
  await assert.rejects(reverse(packet(Buffer.of(0), body)));
  const bad = Buffer.from(body);
  bad[bad.length - 1] ^= 1;
  await assert.rejects(reverse(packet(body, bad, body)), { code: 'ZSTD_error_checksum_wrong' });
  await assert.rejects(reverse(packet(body, skip.subarray(0, -1))));
  for (const next of [body, skip]) {
    for (let n = 1; n <= 3; n++) {
      assert.deepEqual(await reverse(packet(body, next.subarray(0, n))), Buffer.from('a'));
    }
    await assert.rejects(reverse(packet(body, next.subarray(0, 4))), { code: 'Z_BUF_ERROR' });
  }
});

test('binary Zstandard dictionary constraints and encoder budget', options, async () => {
  const make = dictionary => new CompressionPlugin({ type: 'zstd', dictionary });
  for (const length of [0, 1048577]) assert.throws(() => make(Buffer.alloc(length)));
  for (const length of [1, 1048576]) assert.doesNotThrow(() => make(Buffer.alloc(length)));
  let seed = 31;
  const dictionary = Buffer.from(Array.from({ length: 8192 }, () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed >>> 24;
  }));
  const data = Buffer.from(dictionary.subarray(3072, 5120));
  const writer = make(dictionary);
  dictionary.fill(65); // The constructor takes a copy.
  const context = maxOutputBytes => ({ requestId: 'dict-test', metadata: {},
    limits: new DataEngine({ maxInputBytes: 8192, maxOutputBytes }).limits });
  const encoded = await writer.process(data, context(8192));
  assert.deepEqual(await writer.reverse(encoded, context(data.length)), data);
  for (const reader of [make(undefined), make(dictionary)]) {
    await assert.rejects(reader.reverse(encoded, context(data.length)));
  }
  assert.equal((await writer.process(data, context(encoded.length))).length, encoded.length);
  await assert.rejects(writer.process(data, context(encoded.length - 1)));
});

test('dictionary survives frame ends at exact output-buffer boundaries', options, async () => {
  let seed = 31;
  const dictionary = Buffer.from(Array.from({ length: 8192 }, () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed >>> 24;
  }));
  const plugin = new CompressionPlugin({ type: 'zstd', dictionary });
  const context = maxOutputBytes => ({ requestId: 'multi-dict', metadata: {},
    limits: new DataEngine({ maxInputBytes: 65536, maxOutputBytes }).limits });
  const frame = await plugin.process(dictionary, context(65536));
  const packet = Buffer.concat([frame, frame.subarray(1), frame.subarray(1)]);
  const expected = Buffer.concat([dictionary, dictionary, dictionary]);
  assert.deepEqual(await plugin.reverse(packet, context(expected.length)), expected);
  await assert.rejects(plugin.reverse(packet, context(expected.length - 1)));
  await assert.rejects(new CompressionPlugin({ type: 'zstd' }).reverse(frame, context(65536)));
  packet[packet.length - 1] ^= 1;
  await assert.rejects(plugin.reverse(packet, context(expected.length)), { code: 'ZSTD_error_checksum_wrong' });
});
