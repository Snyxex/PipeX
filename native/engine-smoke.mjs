import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { DataEngine } from '@snyxex/pipex';

const { NativeEngine } = createRequire(import.meta.url)('../target/pipex_napi.node');
const config = {
  maxOperations: 8,
  maxInput: 4,
  maxOutput: 4,
  timeoutMs: 0,
  workerThreads: 2,
  workerQueue: 8,
  workerInputBudget: 64,
};
const native = new NativeEngine(config);
const reference = new DataEngine({ maxInputBytes: 4, maxOutputBytes: 4 });
try {
  for (const input of [Buffer.alloc(0), Buffer.from([99, 0, 255, 17, 128, 99]).subarray(1, 5)]) {
    const expected = (await reference.binary.run(input)).data;
    const pending = native.runIdentity(input);
    assert.equal(typeof pending.then, 'function');
    const output = await pending;
    assert.ok(Buffer.isBuffer(output));
    assert.deepEqual(output, expected);
  }
  const input = Buffer.from([1, 2, 3, 4]);
  const pending = native.runIdentity(input);
  input.fill(0);
  assert.deepEqual(await pending, Buffer.from([1, 2, 3, 4]));
  assert.throws(() => native.runIdentity(Buffer.alloc(5)), /InputLimit/);
  const outputs = await Promise.all([1, 2, 3, 4].map(n => native.runIdentity(Buffer.from([n]))));
  assert.deepEqual(outputs, [1, 2, 3, 4].map(n => Buffer.from([n])));
  assert.equal(native.activeOperations(), 0);
} finally {
  await native.close(false, 5000);
}
assert.throws(() => native.runIdentity(Buffer.alloc(0)), /closed/i);
const limited = new NativeEngine({ ...config, maxOutput: 1 });
try {
  await assert.rejects(limited.runIdentity(Buffer.alloc(2)), /OutputBudget/);
} finally {
  await limited.close(true, 5000);
}
for (const invalid of [0, -1, 1.5, NaN, Infinity, 2 ** 53]) {
  assert.throws(() => new NativeEngine({ ...config, maxInput: invalid }), /safe integer/);
}
assert.throws(() => new NativeEngine({ ...config, timeoutMs: -1 }), /timeout/i);
console.log('Native engine identity smoke passed');
