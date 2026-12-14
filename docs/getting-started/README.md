# Getting started

```sh
npm install @snyxex/pipex
```

Requires **Node.js 24 or newer** and ESM. PipeX uses Node.js streams, cryptography, and filesystem facilities; it does not provide a browser build.

## Quick start

This in-memory example requires no native filesystem bindings.

```ts
import { DataEngine, CompressionPlugin } from '@snyxex/pipex';

const engine = new DataEngine().use(
  new CompressionPlugin({ type: 'gzip', level: 6 }),
);

const encoded = await engine.binary.run({ id: 42, status: 'ready' });
const original = await engine.binary.undo<{ id: number; status: string }>(encoded);

console.log(original); // { id: 42, status: 'ready' }
```

## Core concepts

- **DataEngine:** Owns the configured plugin chain, resource limits, operation lifecycle, and binary/file/stream controllers.
- **Controllers:** `engine.binary` processes in-memory values, `engine.file` works with paths under an allowed root, and `engine.stream` connects Node.js streams.
- **Plugin:** Implements `process(Buffer, context)` and optionally `reverse` or `createStream`.
- **Transformation:** Plugins run in registration order. Reverse transformations execute reversible plugins in the opposite order.
- **Capabilities:** Query whether a plugin supports processing, reversal, or native/fallback streaming.
- **Execution context:** Request-scoped metadata, cancellation signal, limits, and optional logging/tracing.
- **Source and destination:** The input and output objects passed to the relevant controller; they are concepts, not exported PipeX classes.

`pack()` and `unpack()` are **serialization-only** operations; they do not apply the transformation pipeline.

Next: [Transformation guides](../guides/transformations.md) and [API reference](../api/reference.md).

The native migration is under development; these examples describe the existing public SDK, not a released native replacement.

