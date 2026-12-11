import { createRequire } from 'node:module';
import { OperationAbortedError, OperationTimeoutError, WorkerPoolClosedError } from '@snyxex/pipex';
import { runNativeIdentity, type NativeIdentityEngine } from './async-bridge.ts';

export type BackendMode = 'typescript' | 'native-experimental';
export interface BackendConfig {
  maxOperations: number;
  maxInput: number;
  maxOutput: number;
  timeoutMs: number;
  workerThreads: number;
  workerQueue: number;
  workerInputBudget: number;
}
interface NativeHandle extends NativeIdentityEngine {
  activeOperations(): number;
  close(force: boolean, graceMs: number): Promise<boolean>;
}
interface Addon {
  backendProtocolVersion(): number;
  NativeEngine: new (config: BackendConfig) => NativeHandle;
}
export interface Backend {
  readonly mode: BackendMode;
  readonly capabilities: Readonly<{ identity: true; compression: false; encryption: false; streaming: false; files: false }>;
  identity(input: Buffer, signal?: AbortSignal, track?: (pending: Promise<unknown>) => void): Promise<Buffer>;
  close(): Promise<void>;
}
const capabilities = Object.freeze({ identity: true, compression: false, encryption: false, streaming: false, files: false } as const);

function validate(config: BackendConfig): BackendConfig {
  const snapshot = { ...config };
  for (const key of ['maxOperations', 'maxInput', 'maxOutput', 'workerThreads', 'workerQueue', 'workerInputBudget'] as const) {
    if (!Number.isSafeInteger(snapshot[key]) || snapshot[key] < 1) throw new RangeError('Invalid backend configuration');
  }
  if (snapshot.workerThreads > 128 || snapshot.workerQueue > 100_000 ||
      !Number.isSafeInteger(snapshot.timeoutMs) || snapshot.timeoutMs < 0 || snapshot.timeoutMs > 0x7fff_ffff) {
    throw new RangeError('Invalid backend configuration');
  }
  return snapshot;
}

function checkSignal(signal?: AbortSignal): void {
  if (!signal?.aborted) return;
  if (signal.reason instanceof OperationAbortedError || signal.reason instanceof OperationTimeoutError) throw signal.reason;
  throw signal.reason instanceof Error && signal.reason.name === 'TimeoutError'
    ? new OperationTimeoutError() : new OperationAbortedError();
}

// Only this fixed repository-local addon is eligible. No environment path
// overrides, implicit download or silent fallback after a native failure.
function loadAddon(): Addon {
  let addon: Addon;
  try {
    addon = createRequire(import.meta.url)('../target/pipex_napi.node') as Addon;
    if (typeof addon.backendProtocolVersion !== 'function' ||
        addon.backendProtocolVersion() !== 1 ||
        typeof addon.NativeEngine !== 'function') throw new Error();
  } catch {
    throw new Error('[PipeX] Experimental native backend unavailable or incompatible');
  }
  return addon;
}

/** Internal identity-only seam. Not a public DataEngine configuration option. */
export function createBackend(config: BackendConfig, mode: BackendMode = 'typescript'): Backend {
  const settings = validate(config);
  if (mode !== 'typescript' && mode !== 'native-experimental') throw new RangeError('Invalid backend mode');
  const native = mode === 'native-experimental' ? new (loadAddon().NativeEngine)(settings) : undefined;
  let closed = false;
  let closing: Promise<void> | undefined;
  return {
    mode,
    capabilities,
    async identity(input, signal, track) {
      if (closed) throw new WorkerPoolClosedError();
      checkSignal(signal);
      if (!Buffer.isBuffer(input)) throw new TypeError('Expected a Buffer');
      if (input.length > settings.maxInput) throw new Error('[PipeX] Input exceeds configured limit');
      if (input.length > settings.maxOutput) throw new Error('[PipeX] Output exceeds configured limit');
      if (native) {
        const effective = settings.timeoutMs === 0 ? signal
          : signal ? AbortSignal.any([signal, AbortSignal.timeout(settings.timeoutMs)])
            : AbortSignal.timeout(settings.timeoutMs);
        return runNativeIdentity(native, input, settings.workerQueue, effective, track);
      }
      return Buffer.from(input);
    },
    close() {
      if (closing) return closing;
      closed = true;
      closing = Promise.resolve().then(async () => {
        if (native) await native.close(false, 30_000);
      });
      return closing;
    },
  };
}
