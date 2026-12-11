import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { Readable, Writable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { test } from 'node:test';
import { CompressionPlugin, DataEngine, supportsZstdCompression } from '@snyxex/pipex';

const vectors = JSON.parse(await readFile(new URL('../fixtures/compression-migration.json', import.meta.url), 'utf8'));
const context = (maxInputBytes, maxOutputBytes) => ({
  requestId: 'compression-contract', metadata: {},
  limits: { ...new DataEngine().limits, maxInputBytes, maxOutputBytes },
});
async function stream(plugin, mode, input, ctx) {
  const chunks = [];
  await pipeline(Readable.from(Array.from(input, b => Buffer.from([b]))),
    plugin.createStream(mode, ctx),
    new Writable({ write(chunk, _, done) { chunks.push(Buffer.from(chunk)); done(); } }));
  return Buffer.concat(chunks);
}

for (const v of vectors) {
  test('independent compression frame: ' + v.type + '/' + v.name,
    { skip: v.type === 'zstd' && !supportsZstdCompression() }, async () => {
    const input = Buffer.from(v.inputHex, 'hex');
    const packet = Buffer.from(v.packetHex, 'hex');
    // Reverse dispatch is determined by the wire header, not writer configuration.
    const reader = new CompressionPlugin({ type: 'none' });
    const writer = new CompressionPlugin({ type: v.type });
    const ctx = context(4096, 4096);
    assert.deepEqual(await reader.reverse(packet, ctx), input);
    assert.deepEqual(await stream(reader, 'decompress', packet, ctx), input);
    const binary = await writer.process(input, ctx);
    const streamed = await stream(writer, 'compress', input, ctx);
    assert.equal(binary[0], packet[0]);
    assert.equal(streamed[0], packet[0]);
    assert.deepEqual(await stream(reader, 'decompress', binary, ctx), input);
    assert.deepEqual(await reader.reverse(streamed, ctx), input);
    if (input.length > 1) {
      const limited = context(4096, input.length - 1);
      await assert.rejects(reader.reverse(packet, limited));
      await assert.rejects(stream(reader, 'decompress', packet, limited));
    }
  });
}

test('compression rejects absent and unknown headers in both paths', async () => {
  const plugin = new CompressionPlugin({ type: 'none' });
  for (const packet of [Buffer.alloc(0), Buffer.from([255])]) {
    await assert.rejects(plugin.reverse(packet, context(128, 128)));
    await assert.rejects(stream(plugin, 'decompress', packet, context(128, 128)));
  }
});

test('pass-through reserves one header byte and supports exact budgets', async () => {
  const plugin = new CompressionPlugin({ type: 'none' });
  const input = Buffer.from('abc');
  const packet = Buffer.concat([Buffer.from([0]), input]);
  assert.deepEqual(await plugin.process(input, context(3, 4)), packet);
  assert.deepEqual(await plugin.reverse(packet, context(4, 3)), input);
  await assert.rejects(plugin.process(input, context(3, 3)));
  await assert.rejects(plugin.reverse(packet, context(4, 2)));
  await assert.rejects(stream(plugin, 'compress', input, context(3, 3)));
});
