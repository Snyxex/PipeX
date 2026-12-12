import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { Readable, Writable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { test } from 'node:test';
import { DataEngine, HashingPlugin } from '@snyxex/pipex';

const vectors = JSON.parse(await readFile(new URL('../fixtures/hmac-migration.json', import.meta.url), 'utf8'));
const context = (limits) => ({ requestId: 'hmac-contract', metadata: {}, ...(limits ? { limits } : {}) });
const failure = error => error.name === 'HashingError' && error.code === 'HASHING_FAILED';
const sink = chunks => new Writable({ write(chunk, _encoding, done) { chunks.push(Buffer.from(chunk)); done(); } });
const fragmented = bytes => Readable.from(Array.from(bytes, byte => Buffer.from([byte])));
async function transform(plugin, mode, bytes, ctx) {
  const chunks = [];
  await pipeline(fragmented(bytes), plugin.createStream(mode, ctx), sink(chunks));
  return Buffer.concat(chunks);
}

for (const vector of vectors) {
  test('HMAC migration vector: ' + vector.algorithm + ' / ' + vector.name, async () => {
    const plugin = new HashingPlugin({ algorithm: vector.algorithm, secret: vector.secret });
    const data = Buffer.from(vector.inputHex, 'hex');
    const expected = Buffer.concat([data, Buffer.from(vector.tagHex, 'hex')]);
    const forward = context();
    const reverse = context();
    assert.equal(plugin.name, 'hashing');
    assert.equal(plugin.version, '3.0.0');
    assert.deepEqual(await plugin.process(data, forward), expected);
    assert.equal(forward.metadata.hmac, vector.tagHex);
    assert.deepEqual(await plugin.reverse(expected, reverse), data);
    assert.equal(reverse.metadata.verified_hmac, vector.tagHex);
    assert.deepEqual(await transform(plugin, 'compress', data), expected);
    assert.deepEqual(await transform(plugin, 'decompress', expected), data);

    const tampered = Buffer.from(expected);
    tampered[tampered.length - 1] ^= 1;
    const badContext = context();
    await assert.rejects(plugin.reverse(tampered, badContext), failure);
    assert.equal(badContext.metadata.verified_hmac, undefined);
    const chunks = [];
    await assert.rejects(pipeline(fragmented(tampered), plugin.createStream('decompress'), sink(chunks)), failure);
    assert.equal(chunks.length, 0, 'unauthenticated bytes must not be delivered');
    const wrong = new HashingPlugin({ algorithm: vector.algorithm, secret: 'wrong-secret-0000' });
    await assert.rejects(wrong.reverse(expected, context()), failure);
  });
}

for (const algorithm of ['sha256', 'sha512']) {
  test('HMAC exact budgets and truncated tags: ' + algorithm, async () => {
    const plugin = new HashingPlugin({ algorithm, secret: '0123456789abcdef' });
    const input = Buffer.from('abc');
    const tagged = await plugin.process(input, context());
    const limit = (maxInputBytes, maxOutputBytes) =>
      context({ ...new DataEngine().limits, maxInputBytes, maxOutputBytes });
    assert.deepEqual(await plugin.process(input, limit(3, tagged.length)), tagged);
    assert.deepEqual(await plugin.reverse(tagged, limit(tagged.length, 3)), input);
    await assert.rejects(plugin.process(input, limit(3, tagged.length - 1)), failure);
    await assert.rejects(plugin.reverse(tagged, limit(tagged.length - 1, 3)), failure);
    await assert.rejects(plugin.reverse(tagged, limit(tagged.length, 2)), failure);
    const short = Buffer.alloc(tagged.length - input.length - 1);
    await assert.rejects(plugin.reverse(short, context()), failure);
    await assert.rejects(transform(plugin, 'decompress', short), failure);
    const chunks = [];
    await assert.rejects(pipeline(fragmented(tagged), plugin.createStream('decompress', limit(tagged.length, 2)), sink(chunks)), failure);
    assert.equal(chunks.length, 0);
  });
}

test('Rust fixtures match the SDK reference packets and UTF-8 keys', async () => {
  const fixture = await readFile(new URL('../fixtures/hmac-migration.txt', import.meta.url), 'utf8');
  const expected = vectors.map(({ name, algorithm, secret, inputHex, tagHex }) =>
    [name, algorithm, Buffer.from(secret, 'utf8').toString('hex'), inputHex, tagHex].join('|'));
  assert.deepEqual(fixture.trimEnd().split('\n'), expected);
});
