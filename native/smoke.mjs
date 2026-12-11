import assert from 'node:assert/strict';
import { DataEngine } from '@snyxex/pipex';
import { identityBuffer } from './buffer.ts';

const engine = new DataEngine({ maxInputBytes: 4, maxOutputBytes: 4 });
for (const input of [Buffer.alloc(0), Buffer.from([99, 0, 255, 17, 128, 99]).subarray(1, 5)]) {
  const result = await engine.binary.run(input);
  const forward = identityBuffer(input, 4, 4);
  assert.ok(Buffer.isBuffer(forward));
  assert.deepEqual(forward, result.data);
  assert.deepEqual(identityBuffer(forward, 4, 4), await engine.binary.undo(result));
}
for (const [maxInputBytes, maxOutputBytes, error] of [[3, 4, /input/i], [4, 3, /output/i]]) {
  const limited = new DataEngine({ maxInputBytes, maxOutputBytes });
  const input = Buffer.alloc(4);
  assert.throws(() => identityBuffer(input, maxInputBytes, maxOutputBytes), error);
  await assert.rejects(limited.binary.run(input), error);
  await assert.rejects(limited.binary.undo(input, 'buffer'), error);
}
for (const invalid of [0, -1, 1.5, NaN, Infinity, 2 ** 53]) {
  assert.throws(() => identityBuffer(Buffer.alloc(0), invalid, 4), /safe integer/);
  assert.throws(() => identityBuffer(Buffer.alloc(0), 4, invalid), /safe integer/);
}
