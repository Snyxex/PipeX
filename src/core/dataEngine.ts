/**
 * DataEngine — the public surface of PipeX
 *
 * Responsibilities:
 *   1. Plugin registry (use / plugins)
 *   2. EventEmitter lifecycle (start, plugin:after, progress, error, end, manifest)
 *   3. Controller wiring (file, binary, stream)
 *   4. Request lifecycle helpers used by controllers (startRequest, endRequest, …)
 *
 * Zero I/O, zero stream logic — all of that lives in core.ts and controllers.
 */

import { EventEmitter }         from 'node:events';
import { randomUUID }           from 'node:crypto';
import { Writable }             from 'node:stream';
import { z }                    from 'zod';
import type { 
  ProcessorPlugin, 
  Logger, 
  Tracer,
  AuditLogger,
  AuditRecord,
  SchemaRegistry,
  EngineConfig
  , EngineLimits
  , EngineSecurityOptions
  , OperationOptions
  , PipelinePreflightOptions
  , PipelinePreflightIssue
  , PipelinePreflightResult
  , RegisteredPluginCapabilities
} from './types.js';
import { DEFAULT_LIMITS, getPluginCapabilities } from './core.js';
import { FileController }       from './controllers/FileController.js';
import { BinaryController }     from './controllers/BinaryController.js';
import { StreamController }     from './controllers/StreamController.js';

import { safeLogger, safeTracer, observe } from './observability.js';
import { registerDeadline } from './operations.js';
import { InvalidPluginCapabilityError } from './errors.js';
import { EncryptionPlugin } from '../plugin/encryption.js';
import { KmsEncryptionPlugin } from '../plugin/kms_encryption.js';
import { PostQuantumEncryptionPlugin } from '../plugin/postQuantumEncryption.js';

const MAX_TIMER_MS = 0x7fff_ffff;

// ─── Typed EventEmitter ───────────────────────────────────────────────────────

interface PipeXEventMap {
  start:          [requestId: string];
  'plugin:after': [name: string, durationMs: number];
  progress:       [bytes: number, requestId: string];
  error:          [err: Error, requestId: string];
  end:            [requestId: string, durationMs?: number];
  manifest:       [manifest: unknown, requestId?: string];
}

export type PluginConstructor<TOptions = unknown> = new (options: TOptions) => ProcessorPlugin;

// ─── Engine ───────────────────────────────────────────────────────────────────

export class DataEngine extends EventEmitter {
  /** Built-in plugin registry for config-driven bootstrap. */
  private static readonly pluginRegistry = new Map<string, (options: unknown) => ProcessorPlugin>();

  /** Register a plugin class for use in fromConfig(). */
  public static registerPlugin<TOptions>(name: string, pluginClass: PluginConstructor<TOptions>): void {
    if (!/^[a-z0-9][a-z0-9-]{0,63}$/i.test(name) || typeof pluginClass !== 'function') {
      throw new Error('[PipeX] Invalid plugin registration');
    }
    this.pluginRegistry.set(name, options => new pluginClass(options as TOptions));
  }

  /**
   * Bootstrap a DataEngine from a configuration object.
   */
  public static async fromConfig(config: EngineConfig): Promise<DataEngine> {
    if (!config || typeof config !== 'object') throw new Error('[PipeX] Configuration must be an object');
    const engine = new DataEngine(config.limits, config);

    if (config.logger) engine.setLogger(config.logger);
    if (config.tracer) engine.setTracer(config.tracer);
    if (config.auditLogger) engine.setAuditLogger(config.auditLogger);
    if (config.dlq) engine.setDlq(config.dlq);
    if (config.schemaRegistry) engine.setSchemaRegistry(config.schemaRegistry);
    if (config.schema) engine.setSchema(config.schema);
    
    if (config.plugins) {
      if (!Array.isArray(config.plugins)) throw new Error('[PipeX] Configuration plugins must be an array');
      for (const p of config.plugins) {
        const createPlugin = this.pluginRegistry.get(p.name);
        if (!createPlugin) throw new Error(`[PipeX] Unknown plugin in config: ${p.name}`);
        try {
          engine.use(createPlugin(p.options));
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          throw new Error(`[PipeX] Failed to initialize plugin "${p.name}": ${message}`, { cause: error });
        }
      }
    }

    return engine;
  }

  // Plugins are readonly from outside; controllers access via #plugins
  readonly #plugins: ProcessorPlugin[] = [];
  #pluginView: readonly ProcessorPlugin[] = Object.freeze([]);
  #pipelineView: readonly string[] = Object.freeze([]);
  #schema?: z.ZodType<any>;
  #registry?: SchemaRegistry;
  #logger?: Logger;
  #tracer?: Tracer;
  #dlq?:    Writable;
  #auditLogger?: AuditLogger;
  #limits: Readonly<EngineLimits>;
  readonly #requirePostQuantum: boolean;
  readonly #activeRequests = new Set<string>();
  readonly #pendingWork = new Map<string, Set<Promise<unknown>>>();
  readonly #finishedRequests = new Set<string>();
  readonly #requestPipelines = new Map<string, readonly string[]>();

  // ── Controllers ─────────────────────────────────────────────────────────────
  readonly file:   FileController;
  readonly binary: BinaryController;
  readonly stream: StreamController;

  constructor(limits: Partial<EngineLimits> = {}, { requirePostQuantum = false }: EngineSecurityOptions = {}) {
    super();
    if (typeof requirePostQuantum !== 'boolean') throw new TypeError('[PipeX] Invalid requirePostQuantum setting');
    this.#requirePostQuantum = requirePostQuantum;
    this.#limits = Object.freeze({ ...DEFAULT_LIMITS, ...limits });
    this.#validateLimits(this.#limits);
    this.file   = new FileController(this);
    this.binary = new BinaryController(this);
    this.stream = new StreamController(this);
  }

  #validateLimits(limits: EngineLimits): void {
    for (const [name, value] of Object.entries(limits)) {
      if (!Number.isSafeInteger(value) || value < 0) {
        throw new Error(`[PipeX] Invalid engine limit ${name}`);
      }
    }
    if (limits.maxInputBytes < 1 || limits.maxOutputBytes < 1 || limits.maxFrameBytes < 1
      || limits.maxFrames < 1 || limits.maxConcurrentOperations < 1 || limits.maxRetryAttempts < 1
      || limits.maxKmsEncryptedKeyBytes < 1 || limits.maxKmsKeyIdBytes < 1) {
      throw new Error('[PipeX] Engine limits must be positive');
    }
    if (limits.operationTimeoutMs > MAX_TIMER_MS || limits.maxKmsEncryptedKeyBytes > 0xffff_ffff) {
      throw new Error('[PipeX] Engine limit exceeds its supported protocol or timer range');
    }
  }

  get limits(): Readonly<EngineLimits> {
    return this.#limits;
  }

  setLimits(limits: Partial<EngineLimits>): this {
    if (this.#activeRequests.size > 0) {
      throw new Error('[PipeX] Cannot modify engine limits while operations are active');
    }
    const next = { ...this.#limits, ...limits };
    this.#validateLimits(next);
    this.#limits = Object.freeze(next);
    return this;
  }

  createOperationSignal(options: OperationOptions = {}): AbortSignal {
    const timeoutMs = options.timeoutMs ?? this.#limits.operationTimeoutMs;
    if (!Number.isSafeInteger(timeoutMs) || timeoutMs < 0 || timeoutMs > MAX_TIMER_MS) {
      throw new Error('[PipeX] Invalid operation timeout');
    }
    const signals = options.signal ? [options.signal] : [];
    if (timeoutMs > 0) signals.push(AbortSignal.timeout(timeoutMs));
    const signal = signals.length === 0 ? new AbortController().signal : AbortSignal.any(signals);
    registerDeadline(signal, timeoutMs);
    return signal;
  }

  /**
   * Set the optional, caller-owned failure sink (legacy DLQ terminology).
   * A failed fallback-transform chunk is written after retries are exhausted;
   * the operation still rejects. PipeX does not persist, replay, end, or own
   * the supplied Writable.
   *
   * @param stream The caller-provided Writable used as a failure sink.
   */
  setDlq(stream: Writable): this {
    if (this.#requirePostQuantum) throw new Error('[PipeX] Failure sinks are disabled by the post-quantum policy');
    if (!stream || typeof stream.write !== 'function') throw new Error('[PipeX] DLQ must be a writable stream');
    this.#dlq = stream;
    return this;
  }

  /** The current caller-provided failure sink, if any. */
  get dlq(): Writable | undefined {
    return this.#dlq;
  }

  /** 
   * Set the engine's logger for structured observability. 
   * Compatible with Pino, Winston, or any logger implementing the Logger interface.
   * 
   * @param logger The logger instance.
   */
  setLogger(logger: Logger): this {
    if (!logger || !['info', 'warn', 'error', 'debug'].every(level => typeof logger[level as keyof Logger] === 'function')) {
      throw new Error('[PipeX] Logger must implement info, warn, error, and debug');
    }
    this.#logger = safeLogger(logger);
    return this;
  }

  /** The current logger instance. */
  get logger(): Logger | undefined {
    return this.#logger;
  }

  /** 
   * Set the engine's tracer for OpenTelemetry-compatible tracing. 
   * 
   * @param tracer The tracer instance.
   */
  setTracer(tracer: Tracer): this {
    if (!tracer || typeof tracer.startSpan !== 'function') throw new Error('[PipeX] Tracer must implement startSpan');
    this.#tracer = safeTracer(tracer);
    return this;
  }

  /** The current tracer instance. */
  get tracer(): Tracer | undefined {
    return this.#tracer;
  }

  /** 
   * Set the engine's audit logger for compliance and security auditing. 
   * 
   * @param logger The audit logger instance.
   */
  setAuditLogger(logger: AuditLogger): this {
    if (!logger || typeof logger.log !== 'function') throw new Error('[PipeX] Audit logger must implement log');
    this.#auditLogger = logger;
    return this;
  }

  /** 
   * Emits an audit record if an audit logger is configured. 
   * This is called automatically by controllers.
   * 
   * @param record The audit record metadata.
   */
  async emitAudit(record: Omit<AuditRecord, 'pluginChain' | 'timestamp'>): Promise<void> {
    if (this.#auditLogger) {
      await this.#auditLogger.log({
        ...record,
        pluginChain: record.operation === 'pack' || record.operation === 'unpack'
          ? [] : [...(this.#requestPipelines.get(record.requestId) ?? this.pipeline)],
        timestamp: Date.now(),
      });
    }
  }

  /** 
   * Set a Schema Registry to fetch schemas dynamically.
   * 
   * @param registry The schema registry provider.
   */
  setSchemaRegistry(registry: SchemaRegistry): this {
    if (!registry || typeof registry.getSchema !== 'function') throw new Error('[PipeX] Schema registry must implement getSchema');
    this.#registry = registry;
    return this;
  }

  /** 
   * Fetch a schema from the registry and set it as the engine's active schema. 
   * 
   * @param subject The name of the schema to fetch.
   * @param version Optional version of the schema.
   */
  async loadSchema(subject: string, version?: number): Promise<void> {
    if (!this.#registry) throw new Error('[PipeX] No Schema Registry configured');
    const schema = await this.#registry.getSchema(subject, version);
    this.setSchema(schema);
  }

  /**
   * Set a global Zod schema for input/output validation.
   * When set, controllers will automatically validate data against this schema.
   */
  setSchema(schema: z.ZodType<any>): this {
    if (!schema || typeof schema.safeParse !== 'function') throw new Error('[PipeX] Schema must implement safeParse');
    this.#schema = schema;
    return this;
  }

  get schema(): z.ZodType<any> | undefined {
    return this.#schema;
  }

  /** Validates data against the registered schema (if any). Throws on failure. */
  validate(data: unknown): void {
    if (this.#schema) {
      const result = this.#schema.safeParse(data);
      if (!result.success) {
        throw new Error('[PipeX] Core Validation failed');
      }
    }
  }

  // ── Plugin registry ──────────────────────────────────────────────────────────

  /** Register a plugin and return this for fluent chaining. */
  use(plugin: ProcessorPlugin): this {
    if (!plugin || typeof plugin.name !== 'string' || plugin.name.length === 0 || plugin.name.length > 128
      || typeof plugin.version !== 'string' || plugin.version.length === 0
      || typeof plugin.process !== 'function') {
      throw new Error('[PipeX] Invalid processor plugin');
    }
    getPluginCapabilities(plugin);
    if (this.#activeRequests.size > 0) {
      throw new Error('[PipeX] Cannot modify the plugin pipeline while operations are active');
    }
    if (this.#plugins.length >= 256) throw new Error('[PipeX] Maximum plugin count exceeded');
    this.#plugins.push(plugin);
    this.#pluginView = Object.freeze([...this.#plugins]);
    this.#pipelineView = Object.freeze(this.#plugins.map(p => `${p.name}@${p.version}`));
    return this;
  }

  /**
   * Read-only view of the registered plugins.
   * Exposed so controllers can iterate without mutating the list.
   */
  get plugins(): readonly ProcessorPlugin[] {
    return this.#pluginView;
  }

  /** Human-readable plugin identifiers in execution order. */
  get pipeline(): readonly string[] {
    return this.#pipelineView;
  }

  /** Runtime-validated capabilities in pipeline order. */
  get pluginCapabilities(): readonly Readonly<RegisteredPluginCapabilities>[] {
    return Object.freeze(this.#pluginView.map(plugin => Object.freeze({
      plugin: `${plugin.name}@${plugin.version}`,
      ...getPluginCapabilities(plugin),
    })));
  }

  /** Checks the configured pipeline's declared capabilities without starting a request. */
  preflight({ target, reverse = false, requireNativeStreaming = false }: PipelinePreflightOptions): PipelinePreflightResult {
    if (target !== 'binary' && target !== 'stream' && target !== 'file') {
      throw new TypeError('[PipeX] Invalid pipeline preflight target');
    }
    const streaming = target !== 'binary';
    const issues: PipelinePreflightIssue[] = [];
    const policyIssue = this.#postQuantumIssue();
    if (policyIssue) issues.push({ code: policyIssue });
    if (streaming && this.schema) issues.push({ code: 'GLOBAL_SCHEMA_UNSUPPORTED' });
    const steps = this.#pluginView.map((plugin, index) => ({ plugin, index }));
    if (reverse) steps.reverse();

    for (const { plugin, index } of steps) {
      const step = { plugin: `${plugin.name}@${plugin.version}`, pluginIndex: index };
      try {
        const capabilities = getPluginCapabilities(plugin);
        if (reverse && !capabilities.reverse) issues.push({ ...step, code: 'REVERSE_UNSUPPORTED' });
        if (streaming && !capabilities.streaming) issues.push({ ...step, code: 'STREAMING_UNSUPPORTED' });
        if (streaming && requireNativeStreaming && capabilities.streamMode === 'fallback') {
          issues.push({ ...step, code: 'NATIVE_STREAMING_REQUIRED' });
        }
      } catch (error) {
        if (!(error instanceof InvalidPluginCapabilityError)) throw error;
        issues.push({ ...step, code: 'PLUGIN_CAPABILITY_INVALID' });
      }
    }
    return Object.freeze({ ok: issues.length === 0, issues: Object.freeze(issues.map(issue => Object.freeze(issue))) });
  }

  // ── Request lifecycle (called by controllers) ────────────────────────────────

  #postQuantumIssue() {
    if (!this.#requirePostQuantum) return undefined;
    if (this.#pluginView.some(plugin => plugin instanceof EncryptionPlugin || plugin instanceof KmsEncryptionPlugin)) {
      return 'CLASSICAL_ENCRYPTION_FORBIDDEN';
    }
    if (!(this.#pluginView.at(-1) instanceof PostQuantumEncryptionPlugin)) {
      return 'POST_QUANTUM_ENCRYPTION_REQUIRED';
    }
    return undefined;
  }

  /** Guards operations that expose raw serialization without encryption. */
  assertSerializationAllowed(): void {
    if (this.#requirePostQuantum) throw new Error('[PipeX] Serialization-only operations are disabled by the post-quantum policy');
  }

  /** Generates a requestId, emits 'start', returns the id. */
  startRequest(metadata: Record<string, unknown> = {}): string {
    const issue = this.#postQuantumIssue();
    if (issue) throw new Error(`[PipeX] Post-quantum policy: ${issue}`);
    if (this.#activeRequests.size >= this.#limits.maxConcurrentOperations) {
      throw new Error('[PipeX] Maximum concurrent operations exceeded');
    }
    const requestId = randomUUID();
    this.#activeRequests.add(requestId);
    this.#requestPipelines.set(requestId, this.pipeline);
    try { this.#logger?.info('[PipeX] Request started', { requestId, ...metadata }); } catch { /* logger isolation */ }
    this.emit('start', requestId);
    return requestId;
  }

  /** Keep capacity reserved for accepted non-cooperative work after caller cancellation. */
  trackWork(requestId: string, pending: Promise<unknown>): void {
    let work = this.#pendingWork.get(requestId);
    if (!work) this.#pendingWork.set(requestId, work = new Set());
    work.add(pending);
    const settled = () => {
      work!.delete(pending);
      if (work!.size === 0) {
        this.#pendingWork.delete(requestId);
        if (this.#finishedRequests.has(requestId)) this.releaseRequest(requestId);
      }
    };
    void pending.then(settled, settled);
  }

  /** Idempotent cleanup, including error paths that fail before transformation starts. */
  releaseRequest(requestId: string): void {
    if (this.#pendingWork.get(requestId)?.size) {
      this.#finishedRequests.add(requestId);
      return;
    }
    this.#activeRequests.delete(requestId);
    this.#finishedRequests.delete(requestId);
    this.#requestPipelines.delete(requestId);
  }

  /** Emits 'end' with optional duration. */
  endRequest(requestId: string, durationMs?: number): void {
    this.releaseRequest(requestId);
    try { this.#logger?.info('[PipeX] Request ended', { requestId, durationMs }); } catch { /* logger isolation */ }
    this.emit('end', requestId, durationMs);
  }

  /** Emits 'progress'. */
  emitProgress(bytes: number, requestId: string): void {
    this.emit('progress', bytes, requestId);
  }

  /** Normalises unknown throws → Error and emits 'error'. */
  emitError(err: unknown, requestId: string): void {
    const error = err instanceof Error ? err : new Error(String(err));
    this.releaseRequest(requestId);
    try { this.#logger?.error('[PipeX] Request failed', { requestId, error: error.message }); } catch { /* logger isolation */ }
    if (this.listenerCount('error') > 0) this.emit('error', error, requestId);
  }

  // ── EventEmitter typed overrides ─────────────────────────────────────────────

  override emit<K extends keyof PipeXEventMap>(
    event: K,
    ...args: PipeXEventMap[K]
  ): boolean {
    if (this.listenerCount(event) === 0) return false;
    const listeners = this.rawListeners(event);
    for (const listener of listeners) observe(() => Reflect.apply(listener, this, args));
    return listeners.length > 0;
  }

  override on<K extends keyof PipeXEventMap>(
    event: K,
    listener: (...args: PipeXEventMap[K]) => void,
  ): this {
    return super.on(event, listener as (...a: unknown[]) => void);
  }

  override once<K extends keyof PipeXEventMap>(
    event: K,
    listener: (...args: PipeXEventMap[K]) => void,
  ): this {
    return super.once(event, listener as (...a: unknown[]) => void);
  }
}
