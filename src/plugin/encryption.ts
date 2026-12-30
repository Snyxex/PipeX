import type { Transform } from 'node:stream';
import { BasePlugin } from '../core/plugin.js';
import { EncryptionError, InvalidKeyError, UnsupportedAlgorithmError } from '../core/errors.js';
import type { ProcessorContext, StreamPluginContext } from '../core/types.js';
import { digestAssociatedData } from './associatedData.js';
import {
  createDecryptionStream,
  createEncryptionStream,
  decryptBuffer,
  encryptBuffer,
  type EncryptionFormatOptions,
} from './encryptionFormat.js';

export type { EncryptionAlgorithm } from './encryptionFormat.js';

/** Shared authenticated-encryption settings. */
export interface EncryptionCommonOptions {
  /** Secret 32-byte encryption key; length is enforced at runtime. */
  readonly key: Buffer;
  /** Maximum plaintext bytes per authenticated frame (default 64 KiB). */
  readonly frameSizeBytes?: number;
  /** Allow reading old records only during an explicit migration. */
  readonly allowLegacyDecrypt?: boolean;
  /** Caller-owned bytes authenticated with the message. */
  readonly associatedData?: Uint8Array;
}
/** AES-256-GCM configuration. */
export interface Aes256GcmOptions extends EncryptionCommonOptions {
  readonly algorithm: 'aes-256-gcm';
}
/** ChaCha20-Poly1305 configuration. */
export interface ChaCha20Poly1305Options extends EncryptionCommonOptions {
  readonly algorithm: 'chacha20-poly1305';
}
/** Algorithm-discriminated encryption settings. */
export type EncryptionOptions = Aes256GcmOptions | ChaCha20Poly1305Options;


/**
 * Authenticated, bounded-memory stream encryption.
 *
 * Version 4 writes the versioned PXAE framed format. The legacy unversioned
 * format can be explicitly enabled for migration, but is never written.
 */
export class EncryptionPlugin extends BasePlugin {
  public readonly name = 'encryption';
  public readonly version = '4.0.0';
  readonly #associatedDataBinding?: Buffer;
  readonly #formatOpts: EncryptionFormatOptions;

  constructor(protected override options: EncryptionOptions) {
    super(options);
    if (!options || !Buffer.isBuffer(options.key) || options.key.length !== 32) throw new InvalidKeyError();
    if (!['aes-256-gcm', 'chacha20-poly1305'].includes(options.algorithm)) throw new UnsupportedAlgorithmError({ transformName: 'encryption', stage: 'configuration' });
    if (options.frameSizeBytes !== undefined
      && (!Number.isSafeInteger(options.frameSizeBytes)
        || options.frameSizeBytes < 1
        || options.frameSizeBytes > 0xffff_ffff)) {
      throw new EncryptionError('[PipeX] Invalid encryption frame size');
    }
    if (options.allowLegacyDecrypt !== undefined && typeof options.allowLegacyDecrypt !== 'boolean') {
      throw new EncryptionError('[PipeX] Invalid legacy decryption setting');
    }
    this.#associatedDataBinding = digestAssociatedData(options.associatedData);
    this.#formatOpts = Object.freeze({ ...options, associatedDataBinding: this.#associatedDataBinding });
  }

  public override async process(data: Buffer, context: ProcessorContext): Promise<Buffer> {
    return encryptBuffer(data, this.#formatOpts, context);
  }

  public override async reverse(data: Buffer, context: ProcessorContext): Promise<Buffer> {
    return decryptBuffer(data, this.#formatOpts, context);
  }

  public createStream(mode: 'compress' | 'decompress', context?: StreamPluginContext): Transform {
    return mode === 'compress'
      ? createEncryptionStream(this.#formatOpts, context)
      : createDecryptionStream(this.#formatOpts, context);
  }
}
