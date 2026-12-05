// Export the Core
export * from './core/core.js';
import { DataEngine } from './core/dataEngine.js';
export { DataEngine };
export { migrateFiles } from './core/fileMigration.js';
export type { FileMigrationEntry, FileMigrationOptions, FileMigrationResult } from './core/fileMigration.js';
export { signFile, verifyFileSignature } from './core/fileSignatures.js';
export type { FileSignatureOptions } from './core/fileSignatures.js';
export { postQuantumTlsOptions } from './core/postQuantumTls.js';
export type { PluginConstructor } from './core/dataEngine.js';
export type {
  ProcessorPlugin,
  ProcessorContext,
  EngineResult,
  PipeXManifest,
  EngineEvents,
  EngineLimits,
  OperationOptions,
  EngineSecurityOptions,
  FileOperationOptions,
  FileProgress,
  PipelinePreflightOptions,
  PipelinePreflightIssue,
  PipelinePreflightResult,
  BinaryUndoOptions,
  StreamPluginContext,
  RetryOptions,
  Logger,
  Span,
  Tracer,
  AuditRecord,
  AuditLogger,
  KmsProvider,
  KmsOperation,
  KmsProviderCapabilities,
  KmsRequestOptions,
  SchemaRegistry,
  EngineConfig,
  PluginCapabilities,
  PluginOperation,
  RegisteredPluginCapabilities,
}                            from './core/types.js';
export { isManifest }        from './core/types.js';

export { BasePlugin } from './core/plugin.js';
export { typedPipeline, TypedPipeline } from './core/typedPipeline.js';
export type { TypedTransform, TypedPipelineOptions } from './core/typedPipeline.js';
export {
  KmsProviderError,
  KmsAuthenticationError,
  KmsProviderAuthenticationError,
  KmsProviderUnavailableError,
  InvalidKmsProviderCapabilityError,
  InvalidPluginCapabilityError,
  OperationAbortedError,
  OperationTimeoutError,
  PipeXError,
  ValidationError,
  CompressionError,
  HashingError,
  PipelineAbortedError,
  UnsupportedAlgorithmError,
  EncryptionError,
  InvalidKeyError,
  AuthenticationError,
  UnsupportedReverseError,
  UnsupportedStreamingError,
  UnsupportedKmsOperationError,
  WorkerPoolClosedError,
  WorkerPoolCloseError,
  WorkerQueueFullError,
  WorkerTaskError,
} from './core/errors.js';
export type { InvalidKmsProviderCapabilityIssue, InvalidPluginCapabilityIssue, PipeXErrorCode } from './core/errors.js';
export { getKmsProviderCapabilities, supportsKmsOperation } from './core/kmsCapabilities.js';

// --- Standard Plugin Library ---
import { HashingPlugin } from './plugin/hashing.js';
import { EncryptionPlugin } from './plugin/encryption.js';
import { PostQuantumEncryptionPlugin } from './plugin/postQuantumEncryption.js';
import { CompressionPlugin } from './plugin/compression.js';
import { BenchmarkPlugin } from './plugin/performance.js';
import { WorkerPoolPlugin } from './plugin/worker.js';
import { ValidationPlugin } from './core/validation.js';
import { KmsEncryptionPlugin } from './plugin/kms_encryption.js';

export type { HashingOptions, HashAlgorithm } from './plugin/hashing.js';
export type { EncryptionOptions, EncryptionAlgorithm } from './plugin/encryption.js';
export type { PostQuantumEncryptionAlgorithm, PostQuantumEncryptionOptions } from './plugin/postQuantumEncryption.js';
export { supportsPostQuantumEncryption } from './plugin/postQuantumEncryption.js';
export { inspectEncryptionEnvelope } from './plugin/encryptionEnvelope.js';
export { resolveEncryptionPlugin } from './plugin/encryptionKeyResolver.js';
export type { EncryptionKeyResolver } from './plugin/encryptionKeyResolver.js';
export type { EncryptionEnvelopeInfo } from './plugin/encryptionEnvelope.js';
export type { CompressionOptions, CompressionType } from './plugin/compression.js';
export type { ZstdCompressionOptions } from './plugin/compression.js';
export { supportsZstdCompression } from './plugin/compression.js';
export type { WorkerPoolOptions } from './plugin/worker.js';
export type { ValidationOptions } from './core/validation.js';
export type { KmsEncryptionOptions } from './plugin/kms_encryption.js';

export const Plugins = {
  Hashing: HashingPlugin,
  Encryption: EncryptionPlugin,
  PostQuantumEncryption: PostQuantumEncryptionPlugin,
  Compression: CompressionPlugin,
  Benchmark: BenchmarkPlugin,
  WorkerPool: WorkerPoolPlugin,
  Validation: ValidationPlugin,
  KmsEncryption: KmsEncryptionPlugin,
} as const;

// Make config-driven setup work out of the box while keeping custom plugin
// registration available through DataEngine.registerPlugin().
DataEngine.registerPlugin('hashing', HashingPlugin);
DataEngine.registerPlugin('encryption', EncryptionPlugin);
DataEngine.registerPlugin('post-quantum-encryption', PostQuantumEncryptionPlugin);
DataEngine.registerPlugin('compression', CompressionPlugin);
DataEngine.registerPlugin('benchmark', BenchmarkPlugin);
DataEngine.registerPlugin('worker-pool', WorkerPoolPlugin);
DataEngine.registerPlugin('validation', ValidationPlugin);
DataEngine.registerPlugin('kms-encryption', KmsEncryptionPlugin);

// Also export individually for those who prefer it
export { HashingPlugin, EncryptionPlugin, PostQuantumEncryptionPlugin, CompressionPlugin, BenchmarkPlugin, WorkerPoolPlugin, ValidationPlugin, KmsEncryptionPlugin };
