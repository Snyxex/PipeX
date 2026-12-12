import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { OperationAbortedError, OperationTimeoutError, WorkerQueueFullError, WorkerTaskError } from '@snyxex/pipex';
import { runNativeIdentity, mapNativeError } from './async-bridge.ts';

const { NativeEngine } = createRequire(import.meta.url)('../target/pipex_napi.node');
const engine = new NativeEngine({
  maxOperations: 8, maxInput: 64, maxOutput: 64, timeoutMs: 0,
  workerThreads: 2, workerQueue: 8, workerInputBudget: 512,
});
try {
  assert.deepEqual(await runNativeIdentity(engine, Buffer.from('PipeX'), 8), Buffer.from('PipeX'));
  const pre = new AbortController();
  pre.abort();
  await assert.rejects(runNativeIdentity(engine, Buffer.alloc(0), 8, pre.signal), OperationAbortedError);

  // The JS abort must win even if the native worker has already computed
  // its result but the corresponding promise has not yet been delivered.
  const controller = new AbortController();
  let actual;
  const result = runNativeIdentity(engine, Buffer.from('cancel'), 8, controller.signal, pending => { actual = pending; });
  controller.abort();
  await assert.rejects(result, OperationAbortedError);
  await Promise.allSettled([actual]);
  assert.equal(engine.activeOperations(), 0);

  const handle = engine.startIdentity(Buffer.from('once'));
  const pending = handle.wait();
  assert.throws(() => handle.wait(), /already consumed/);
  assert.deepEqual(await pending, Buffer.from('once'));
} finally {
  await engine.close(false, 5000);
}

// A controlled pending request verifies caller rejection is distinct
// from underlying settlement, without depending on thread timing.
let resolveActual;
let cancellationCount = 0;
const actual = new Promise(resolve => { resolveActual = resolve; });
const mock = { startIdentity() { return { cancel() { cancellationCount++; }, wait() { return actual; } }; } };
const controller = new AbortController();
let tracked;
const caller = runNativeIdentity(mock, Buffer.alloc(0), 8, controller.signal, pending => { tracked = pending; });
controller.abort(new DOMException('deadline', 'TimeoutError'));
await assert.rejects(caller, OperationTimeoutError);
assert.equal(tracked, actual);
assert.equal(cancellationCount, 1);
resolveActual(Buffer.from('late result'));
await tracked;

assert.ok(mapNativeError(new Error('[PipeX] Native engine: Worker(Admission(QueueFull))'), 8) instanceof WorkerQueueFullError);
assert.ok(mapNativeError(new Error('[PipeX] Native engine: Worker(Timeout)'), 8) instanceof OperationTimeoutError);
const sanitized = mapNativeError(new Error('secret marker'), 8);
assert.ok(sanitized instanceof WorkerTaskError);
assert.ok(!sanitized.message.includes('secret marker'));
console.log('Native async bridge smoke passed');
