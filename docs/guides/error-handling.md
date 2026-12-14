# Error handling

Operations reject on invalid configuration, unsupported reverse/stream operations, resource-limit violations, authentication failures, aborted operations, timeouts, and underlying stream/filesystem errors. Typed errors include `PipeXError`, `UnsupportedReverseError`, `UnsupportedStreamingError`, `OperationAbortedError`, `OperationTimeoutError`, and worker/KMS errors. Check `error.code` on `PipeXError` when branching on supported classifications; other errors may be ordinary `Error` instances.

```ts
import { OperationTimeoutError } from '@snyxex/pipex';

try {
  await engine.binary.run('data', { timeoutMs: 1000 });
} catch (error) {
  if (error instanceof OperationTimeoutError) {
    console.error('Transformation timed out');
  } else {
    throw error;
  }
}
```

