import {
  OperationAbortedError,
  OperationTimeoutError,
  WorkerPoolClosedError,
  WorkerQueueFullError,
  WorkerTaskError,
} from '@snyxex/pipex';

export interface NativeRequestHandle {
  cancel(): void;
  wait(): Promise<Buffer>;
}

export interface NativeIdentityEngine {
  startIdentity(input: Buffer): NativeRequestHandle;
}

function abortError(signal: AbortSignal): Error {
  if (signal.reason instanceof OperationAbortedError || signal.reason instanceof OperationTimeoutError) {
    return signal.reason;
  }
  return signal.reason instanceof Error && signal.reason.name === 'TimeoutError'
    ? new OperationTimeoutError()
    : new OperationAbortedError();
}

// Internal bridge for the exact typed labels emitted by the current addon.
// Never forward unknown native exception messages or attach arbitrary causes.
export function mapNativeError(error: unknown, maxQueue: number): Error {
  const message = error instanceof Error ? error.message : '';
  switch (message) {
    case '[PipeX] Native engine: Operation(Aborted)':
    case '[PipeX] Native engine: Worker(Aborted)':
      return new OperationAbortedError();
    case '[PipeX] Native engine: Operation(Timeout)':
    case '[PipeX] Native engine: Worker(Timeout)':
      return new OperationTimeoutError();
    case '[PipeX] Native engine closed':
    case '[PipeX] Native engine: Worker(Admission(Closed))':
      return new WorkerPoolClosedError();
    case '[PipeX] Native engine: Worker(Admission(QueueFull))':
      return new WorkerQueueFullError(maxQueue);
    case '[PipeX] Native engine: InputLimit':
      return new Error('[PipeX] Input exceeds configured limit');
    case '[PipeX] Native engine: Worker(OutputBudget)':
      return new Error('[PipeX] Output exceeds configured limit');
    case '[PipeX] Native engine: Operation(Capacity)':
      return new Error('[PipeX] Maximum concurrent operations exceeded');
    default:
      return new WorkerTaskError('native-identity');
  }
}

/** Internal adapter: reject promptly on abort while observing actual settlement. */
export async function runNativeIdentity(
  engine: NativeIdentityEngine,
  input: Buffer,
  maxQueue: number,
  signal?: AbortSignal,
  track?: (pending: Promise<unknown>) => void,
): Promise<Buffer> {
  if (signal?.aborted) throw abortError(signal);
  let request: NativeRequestHandle;
  let pending: Promise<Buffer>;
  try {
    request = engine.startIdentity(input);
    try {
      pending = request.wait();
    } catch (error) {
      request.cancel();
      throw error;
    }
  } catch (error) {
    throw mapNativeError(error, maxQueue);
  }

  // Observe the actual native promise, even after the caller stops waiting.
  const observed = pending.then(value => value, error => { throw mapNativeError(error, maxQueue); });
  void observed.catch(() => undefined);
  try {
    track?.(pending);
  } catch (error) {
    request.cancel();
    throw error;
  }
  if (!signal) return observed;
  return new Promise<Buffer>((resolve, reject) => {
    let settled = false;
    const cleanup = () => signal.removeEventListener('abort', onAbort);
    const onAbort = () => {
      if (settled) return;
      settled = true;
      cleanup();
      try { request.cancel(); } catch { /* caller abort must still settle */ }
      reject(abortError(signal));
    };
    signal.addEventListener('abort', onAbort, { once: true });
    void observed.then(value => {
      if (settled) return;
      if (signal.aborted) { onAbort(); return; }
      settled = true;
      cleanup();
      resolve(value);
    }, error => {
      if (settled) return;
      if (signal.aborted) { onAbort(); return; }
      settled = true;
      cleanup();
      reject(error);
    });
    if (signal.aborted) onAbort();
  });
}
