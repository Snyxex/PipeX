import assert from 'node:assert/strict';
import { OperationAbortedError, WorkerPoolClosedError } from '@snyxex/pipex';
import { createBackend } from './backend.ts';

const config = {
  maxOperations: 8, maxInput: 4, maxOutput: 4, timeoutMs: 0,
  workerThreads: 2, workerQueue: 8, workerInputBudget: 64,
};
for (const mode of ['typescript', 'native-experimental']) {
  const backend = createBackend(config, mode);
  try {
    assert.equal(backend.mode, mode);
    assert.deepEqual(backend.capabilities, {
      identity: true, compression: false, encryption: false, streaming: false, files: false,
    });
    assert.ok(Object.isFrozen(backend.capabilities));
    const input = Buffer.from([1, 2, 3, 4]);
    const pending = backend.identity(input);
    input.fill(0);
    assert.deepEqual(await pending, Buffer.from([1, 2, 3, 4]));
    assert.deepEqual(await backend.identity(Buffer.alloc(0)), Buffer.alloc(0));
    await assert.rejects(backend.identity(Buffer.alloc(5)), /Input exceeds/);
    const aborted = new AbortController();
    aborted.abort();
    await assert.rejects(backend.identity(Buffer.alloc(0), aborted.signal), OperationAbortedError);
  } finally {
    const closing = backend.close();
    assert.equal(backend.close(), closing);
    await closing;
  }
  await assert.rejects(backend.identity(Buffer.alloc(0)), WorkerPoolClosedError);
}
const defaultBackend = createBackend({ ...config, maxOutput: 1 });
try {
  assert.equal(defaultBackend.mode, 'typescript');
  await assert.rejects(defaultBackend.identity(Buffer.alloc(2)), /Output exceeds/);
} finally {
  await defaultBackend.close();
}
assert.throws(() => createBackend(config, 'auto'), /Invalid backend mode/);
for (const invalid of [0, -1, 0.5, Infinity, NaN]) {
  assert.throws(() => createBackend({ ...config, maxInput: invalid }), /Invalid backend configuration/);
}
console.log('Internal backend selection smoke passed');
