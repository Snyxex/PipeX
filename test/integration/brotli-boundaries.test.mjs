import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { CompressionPlugin, DataEngine } from '@snyxex/pipex';

const vectors = JSON.parse(await readFile(new URL('../fixtures/compression-migration.json', import.meta.url)));
const binary = vectors.find(v => v.type === 'brotli' && v.name === 'binary');
const packet = Buffer.from(binary.packetHex, 'hex');
const data = Buffer.from(binary.inputHex, 'hex');
const plugin = new CompressionPlugin({ type: 'brotli' });
function context(maxInputBytes, maxOutputBytes) {
  return { requestId: 'brotli-contract', metadata: {}, limits: { ...new DataEngine().limits, maxInputBytes, maxOutputBytes } };
}

test('binary Brotli returns the first complete stream and charges the full packet', async () => {
  for (const suffix of [Buffer.alloc(0), Buffer.of(0), Buffer.of(255), packet.subarray(1)]) {
    const input = Buffer.concat([packet, suffix]);
    assert.deepEqual(await plugin.reverse(input, context(input.length, data.length)), data);
    if (input.length > data.length) {
      await assert.rejects(plugin.reverse(input, context(input.length - 1, data.length)));
    }
  }
  await assert.rejects(plugin.reverse(packet, context(packet.length, data.length - 1)));
});

test('binary Brotli rejects a missing end and the large-window extension', async () => {
  for (let end = 1; end < packet.length; end++) {
    await assert.rejects(plugin.reverse(packet.subarray(0, end), context(128, 128)));
  }
  // Complete Node zlib records for ASCII A at lgwin 10, 24 and extended 25.
  for (const hex of ['02210000044103', '020f00804103']) {
    assert.deepEqual(await plugin.reverse(Buffer.from(hex, 'hex'), context(128, 128)), Buffer.from('A'));
  }
  await assert.rejects(plugin.reverse(Buffer.from('0211190000024103', 'hex'), context(128, 128)));
});

test('binary Brotli levels and default include the wire prefix in the output budget', async () => {
  for (const level of [undefined, ...Array.from({ length: 12 }, (_, n) => n)]) {
    const writer = new CompressionPlugin({ type: 'brotli', level });
    const encoded = await writer.process(data, context(128, 128));
    assert.equal(encoded[0], 2);
    assert.deepEqual(await plugin.reverse(encoded, context(128, 128)), data);
    assert.equal((await writer.process(data, context(128, encoded.length))).length, encoded.length);
    await assert.rejects(writer.process(data, context(128, encoded.length - 1)));
  }
});
