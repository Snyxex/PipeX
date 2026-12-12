import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Readable, Writable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { assertMessagePackFrameLimits, buildFrameLimitTransform } from '@snyxex/pipex';

const vectors = readFileSync(new URL('../fixtures/frame-limits.txt', import.meta.url), 'utf8');
const errors = {
  invalid: /\[PipeX\] Invalid MessagePack input$/,
  incomplete: /Invalid MessagePack input: incomplete frame$/,
  size: /MessagePack frame exceeds/,
  count: /Frame count exceeds/,
};
for (const line of vectors.trim().split('\n').filter(line => !line.startsWith('#'))) {
  const [name, bytes, frames, hex, outcome] = line.split(/\s+/);
  test('MessagePack frame contract: ' + name, async () => {
    const input = Buffer.from(hex === '-' ? '' : hex, 'hex');
    const limits = [Number(bytes), Number(frames)];
    const ends = outcome === '-' ? [] : outcome.split(',').map(Number);
    const error = errors[outcome];
    const scan = () => assertMessagePackFrameLimits(input, ...limits);
    if (error) assert.throws(scan, error);
    else assert.equal(scan(), ends.length);
    const partitions = Array.from({ length: input.length + 1 }, (_, i) =>
      [input.subarray(0, i), input.subarray(i)]);
    partitions.push(Array.from(input, byte => Buffer.from([byte])));
    for (const chunks of partitions) {
      const observed = [];
      const done = pipeline(Readable.from(chunks), buildFrameLimitTransform(...limits),
        new Writable({write(chunk, _, cb) { observed.push(chunk.toString('hex')); cb(); }}));
      if (error) await assert.rejects(done, error);
      else {
        await done;
        assert.deepEqual(observed, ends.map((end, i) => input.subarray(ends[i-1] ?? 0, end).toString('hex')));
      }
    }
  });
}
