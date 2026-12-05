/**
 * FileController — file-to-file operations
 *
 * engine.file.process(input, output)
 * engine.file.reverse(input, output)
 * engine.file.pack(input, output)     → write msgpack + manifest header
 * engine.file.unpack(input, output)   → read msgpack, write NDJSON
 */

import { compose, Transform, Writable, type Readable } from 'node:stream';
import { finished } from 'node:stream/promises';
import { EncryptionPlugin } from '../../plugin/encryption.js';
import { PostQuantumEncryptionPlugin } from '../../plugin/postQuantumEncryption.js';
import { openAtomicFileSession, openFileSource } from '../secureFiles.js';
import { awaitOperation, throwIfAborted } from '../operations.js';
import type { DataEngine }                     from '../dataEngine.js';
import {
  buildManifest,
  buildManifestHeaderTransform,
  buildManifestExtractTransform,
  buildNdjsonTransform,
  buildTransformChain,
  createPackrStream,
  createUnpackrStream,
  runPipeline,
  buildByteLimitTransform,
  buildFrameLimitTransform,
  buildObjectLimitTransform,
  buildKnownValueByteLimitTransform,
} from '../core.js';
import type { FileOperationOptions, PipeXManifest, StreamPluginContext } from '../types.js';

function observeInput(source: Readable, totalBytes: number | undefined, callback?: FileOperationOptions['onProgress']): Readable {
  if (!callback) return source;
  const started = performance.now();
  let bytesRead = 0;
  const report = () => {
    const elapsedMs = performance.now() - started;
    try {
      callback(totalBytes === undefined ? { bytesRead, elapsedMs } : {
        bytesRead, elapsedMs, totalBytes, fraction: totalBytes === 0 ? 1 : Math.min(1, bytesRead / totalBytes),
      });
    } catch { /* isolate progress observers */ }
  };
  return compose(source, new Transform({
    transform(chunk: Buffer, _encoding, done) {
      bytesRead += chunk.length;
      report();
      done(null, chunk);
    },
    flush(done) {
      if (bytesRead === 0) report();
      done();
    },
  }));
}

export class FileController {
  readonly #engine: DataEngine;

  constructor(engine: DataEngine) {
    this.#engine = engine;
  }

  async #withAtomicOutput(
    inputPath: string,
    outputPath: string,
    allowedRoot: string | undefined,
    signal: AbortSignal,
    options: FileOperationOptions,
    run: (source: Readable, destination: Writable) => Promise<void>,
  ): Promise<void> {
    const session = openAtomicFileSession(inputPath, outputPath, allowedRoot);
    const source = observeInput(session.source, session.inputBytes, options.onProgress);
    try {
      await run(source, session.destination);
      throwIfAborted(signal);
      session.commit();
    } finally {
      source.destroy();
      await session.dispose();
    }
  }

  #streamContext(requestId: string, signal: AbortSignal): StreamPluginContext {
    return { requestId, signal, track: pending => this.#engine.trackWork(requestId, pending), limits: this.#engine.limits, logger: this.#engine.logger, tracer: this.#engine.tracer };
  }

  /**
   * Source file → Plugin pipeline (compress) → Destination file.
   */
  async process(inputPath: string, outputPath: string, allowedRoot?: string, options: FileOperationOptions = {}): Promise<void> {
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const requestId = this.#engine.startRequest();
    try {
      if (this.#engine.schema) throw new Error('[PipeX] Global object schemas cannot validate raw file streams');
      await this.#withAtomicOutput(inputPath, outputPath, allowedRoot, signal, options, async (src, dst) => {
        const context = this.#streamContext(requestId, signal);
        const transforms = [
          buildByteLimitTransform(this.#engine.limits.maxInputBytes, 'input'),
          ...buildTransformChain(this.#engine.plugins, 'compress', false, bytes => this.#engine.emitProgress(bytes, requestId), this.#engine.logger, this.#engine.tracer, this.#engine.dlq, context),
          buildByteLimitTransform(this.#engine.limits.maxOutputBytes, 'output'),
        ];
        await runPipeline(src, transforms, dst, { signal });
      });
      await awaitOperation(this.#engine.emitAudit({ requestId, operation: 'process', metadata: { controller: 'file' } }), signal, pending => this.#engine.trackWork(requestId, pending));
      throwIfAborted(signal);
      this.#engine.endRequest(requestId);
    } catch (err: unknown) {
      this.#engine.emitError(err, requestId);
      throw err;
    }
  }

  /**
   * Source file → Plugin pipeline (decompress, reversed) → Destination file.
   */
  async reverse(inputPath: string, outputPath: string, allowedRoot?: string, options: FileOperationOptions = {}): Promise<void> {
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const requestId = this.#engine.startRequest();
    try {
      if (this.#engine.schema) throw new Error('[PipeX] Global object schemas cannot validate raw file streams');
      await this.#withAtomicOutput(inputPath, outputPath, allowedRoot, signal, options, async (src, dst) => {
        const context = this.#streamContext(requestId, signal);
        const transforms = [
          buildByteLimitTransform(this.#engine.limits.maxInputBytes, 'input'),
          ...buildTransformChain(this.#engine.plugins, 'decompress', true, bytes => this.#engine.emitProgress(bytes, requestId), this.#engine.logger, this.#engine.tracer, this.#engine.dlq, context),
          buildByteLimitTransform(this.#engine.limits.maxOutputBytes, 'output'),
        ];
        await runPipeline(src, transforms, dst, { signal });
      });
      await awaitOperation(this.#engine.emitAudit({ requestId, operation: 'reverse', metadata: { controller: 'file' } }), signal, pending => this.#engine.trackWork(requestId, pending));
      throwIfAborted(signal);
      this.#engine.endRequest(requestId);
    } catch (err: unknown) {
      this.#engine.emitError(err, requestId);
      throw err;
    }
  }

  /** Authenticates a complete encrypted file through the reverse chain. */
  async verify(inputPath: string, allowedRoot?: string, options: FileOperationOptions = {}): Promise<void> {
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const requestId = this.#engine.startRequest();
    try {
      if (!this.#engine.plugins.some(plugin => plugin instanceof EncryptionPlugin || plugin instanceof PostQuantumEncryptionPlugin)) {
        throw new Error('[PipeX] File verification requires built-in file encryption');
      }
      const { issues } = this.#engine.preflight({ target: 'file', reverse: true, requireNativeStreaming: true });
      if (issues.length) throw new Error(`[PipeX] File verification preflight failed: ${issues[0]?.code}`);
      const session = openFileSource(inputPath, allowedRoot);
      const source = observeInput(session.source, session.inputBytes, options.onProgress);
      try {
        const context = this.#streamContext(requestId, signal);
        const transforms = buildTransformChain(this.#engine.plugins, 'decompress', true,
          bytes => this.#engine.emitProgress(bytes, requestId), this.#engine.logger, this.#engine.tracer, undefined, context);
        await runPipeline(source, [
          buildByteLimitTransform(this.#engine.limits.maxInputBytes, 'input'),
          ...transforms,
          buildByteLimitTransform(this.#engine.limits.maxOutputBytes, 'output'),
        ], new Writable({ write(_chunk, _encoding, done) { done(); } }), { signal });
      } finally {
        source.destroy();
        await session.dispose();
      }
      await awaitOperation(this.#engine.emitAudit({
        requestId, operation: 'reverse', metadata: { controller: 'file', verification: true },
      }), signal, pending => this.#engine.trackWork(requestId, pending));
      throwIfAborted(signal);
      this.#engine.endRequest(requestId);
    } catch (error) {
      this.#engine.emitError(error, requestId);
      throw error;
    }
  }

  /** Reverses the source chain and applies the destination chain in an atomic file session. */
  async reencrypt(
    inputPath: string,
    outputPath: string,
    destinationEngine: DataEngine,
    allowedRoot?: string,
    options: FileOperationOptions = {},
  ): Promise<void> {
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const chains = [
      { engine: this.#engine, reverse: true },
      { engine: destinationEngine, reverse: false },
    ];
    for (const { engine, reverse } of chains) {
      if (!engine.plugins.some(plugin => plugin instanceof EncryptionPlugin || plugin instanceof PostQuantumEncryptionPlugin)) {
        throw new Error('[PipeX] File re-encryption requires built-in framed encryption in both pipelines');
      }
      const { issues } = engine.preflight({ target: 'file', reverse, requireNativeStreaming: true });
      const issue = issues[0];
      if (issue) {
        const step = 'plugin' in issue ? ` (${issue.plugin})` : '';
        throw new Error(`[PipeX] File re-encryption preflight failed: ${issue.code}${step}`);
      }
    }

    await this.#withAtomicOutput(inputPath, outputPath, allowedRoot, signal, options, async (source, destination) => {
      const endpoint = destinationEngine.stream.into(destination, { signal });
      const completion = finished(endpoint, { cleanup: true });
      // The endpoint may fail before the inverse pipeline admits its request.
      const cleanup = completion.catch(() => undefined);
      try {
        await this.#engine.stream.pipe(source, endpoint, true, { signal });
        await completion;
      } finally {
        endpoint.destroy();
        await cleanup;
      }
    });
  }

  /**
   * Source file → PackrStream → manifest header → Destination msgpack file.
   *
   * Output format: [ PipeXManifest frame ][ ...data frames ]
   * The serialization-only manifest declares an empty plugin chain.
   */
  async pack(inputPath: string, outputPath: string, allowedRoot?: string, options: FileOperationOptions = {}): Promise<void> {
    this.#engine.assertSerializationAllowed();
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const requestId = this.#engine.startRequest();
    try {
      await this.#withAtomicOutput(inputPath, outputPath, allowedRoot, signal, options, async (src, dst) => {
        const transforms = [
          buildByteLimitTransform(this.#engine.limits.maxInputBytes, 'input'),
          buildObjectLimitTransform(this.#engine.limits.maxFrames),
          buildKnownValueByteLimitTransform(this.#engine.limits.maxFrameBytes, 'MessagePack frame'),
          createPackrStream(),
          buildManifestHeaderTransform(buildManifest([])),
          buildFrameLimitTransform(
            this.#engine.limits.maxFrameBytes,
            Math.min(Number.MAX_SAFE_INTEGER, this.#engine.limits.maxFrames + 1),
          ),
          buildByteLimitTransform(this.#engine.limits.maxOutputBytes, 'output'),
        ];
        await runPipeline(src, transforms, dst, { signal });
      });
      await awaitOperation(this.#engine.emitAudit({ requestId, operation: 'pack', metadata: { controller: 'file' } }), signal, pending => this.#engine.trackWork(requestId, pending));
      throwIfAborted(signal);
      this.#engine.endRequest(requestId);
    } catch (err: unknown) {
      this.#engine.emitError(err, requestId);
      throw err;
    }
  }

  /**
   * Source msgpack file → UnpackrStream → manifest extraction → NDJSON → Destination file.
   *
   * Fires 'manifest' event with the recovered PipeXManifest before streaming data.
   */
  async unpack(inputPath: string, outputPath: string, allowedRoot?: string, options: FileOperationOptions = {}): Promise<void> {
    this.#engine.assertSerializationAllowed();
    const signal = this.#engine.createOperationSignal(options);
    throwIfAborted(signal);
    const requestId = this.#engine.startRequest();
    try {
      await this.#withAtomicOutput(inputPath, outputPath, allowedRoot, signal, options, async (src, dst) => {
        const unpacker = createUnpackrStream(this.#engine.limits.maxInputBytes);
        const extract = buildManifestExtractTransform((manifest: PipeXManifest) => {
          const expected: string[] = [];
          if (manifest.plugins.length !== expected.length || manifest.plugins.some((plugin, index) => plugin !== expected[index])) {
            throw new Error('[PipeX] Manifest plugin chain does not match the configured engine');
          }
          this.#engine.emit('manifest', manifest, requestId);
        });
        const ndjson = buildNdjsonTransform();
        const validate = new Transform({
          writableObjectMode: true,
          readableObjectMode: true,
          transform: (value: unknown, _encoding, callback) => {
            try { this.#engine.validate(value); callback(null, value); }
            catch (error) { callback(error as Error); }
          },
        });
        await runPipeline(src, [
          buildByteLimitTransform(this.#engine.limits.maxInputBytes, 'input'),
          buildFrameLimitTransform(
            this.#engine.limits.maxFrameBytes,
            Math.min(Number.MAX_SAFE_INTEGER, this.#engine.limits.maxFrames + 1),
          ),
          unpacker,
          extract,
          buildObjectLimitTransform(this.#engine.limits.maxFrames),
          validate,
          ndjson,
          buildByteLimitTransform(this.#engine.limits.maxOutputBytes, 'output'),
        ], dst, { signal });
      });
      await awaitOperation(this.#engine.emitAudit({ requestId, operation: 'unpack', metadata: { controller: 'file' } }), signal, pending => this.#engine.trackWork(requestId, pending));
      throwIfAborted(signal);
      this.#engine.endRequest(requestId);
    } catch (err: unknown) {
      this.#engine.emitError(err, requestId);
      throw err;
    }
  }
}
