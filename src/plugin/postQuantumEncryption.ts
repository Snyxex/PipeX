import { webcrypto } from 'node:crypto';
import { addAbortSignal, compose, Duplex, PassThrough, Readable } from 'node:stream';
import { types } from 'node:util';
import { AuthenticationError, EncryptionError, UnsupportedAlgorithmError } from '../core/errors.js';
import { throwIfAborted } from '../core/operations.js';
import { BasePlugin } from '../core/plugin.js';
import { DEFAULT_LIMITS, pluginInputLimit, pluginOutputLimit } from '../core/resourceLimits.js';
import type { ProcessorContext, StreamPluginContext } from '../core/types.js';
import { POST_QUANTUM_SUITES as SUITES, PXKQ, type PostQuantumEncryptionAlgorithm } from './encryptionEnvelope.js';
import { digestAssociatedData } from './associatedData.js';
import {
  createDecryptionStream,
  createEncryptionStream,
  decryptBuffer,
  encryptBuffer,
  planEncryption,
  type EncryptionFormatOptions,
} from './encryptionFormat.js';

const { magic: MAGIC, version: VERSION, prefixBytes: PREFIX_BYTES } = PXKQ;
const STREAM_CHUNK_BYTES = 64 * 1024;
const { subtle } = webcrypto;

export type { PostQuantumEncryptionAlgorithm } from './encryptionEnvelope.js';
export type PostQuantumEncryptionOptions = {
  readonly algorithm: PostQuantumEncryptionAlgorithm;
  readonly frameSizeBytes?: number;
  readonly associatedData?: Uint8Array;
} & (
  | { readonly publicKey: webcrypto.CryptoKey; readonly privateKey?: webcrypto.CryptoKey }
  | { readonly publicKey?: webcrypto.CryptoKey; readonly privateKey: webcrypto.CryptoKey }
);

type EncryptionContext = ProcessorContext | StreamPluginContext;

/** Reports whether the current runtime exposes both operations for this KEM. */
export function supportsPostQuantumEncryption(algorithm: PostQuantumEncryptionAlgorithm): boolean {
  if (!Object.hasOwn(SUITES, algorithm)) return false;
  const subtleClass = subtle.constructor as { supports?: (operation: string, algorithm: string) => boolean };
  return subtleClass.supports?.('encapsulateBits', algorithm) === true
    && subtleClass.supports('decapsulateBits', algorithm);
}

function assertKey(key: webcrypto.CryptoKey, algorithm: PostQuantumEncryptionAlgorithm, role: 'public' | 'private'): void {
  const usage = role === 'public' ? 'encapsulateBits' : 'decapsulateBits';
  if (!types.isCryptoKey(key) || key.type !== role || key.algorithm.name !== algorithm || !key.usages.includes(usage)) {
    throw new EncryptionError(`[PipeX] Invalid post-quantum ${role} key for the configured KEM`);
  }
}

function outputLimits(context: EncryptionContext | undefined, headerBytes: number) {
  const maxOutputBytes = pluginOutputLimit(context) - headerBytes;
  if (maxOutputBytes <= 0) throw new EncryptionError(`[PipeX] Encryption output exceeds ${pluginOutputLimit(context)} bytes`);
  return { limits: { ...(context?.limits ?? DEFAULT_LIMITS), maxOutputBytes } };
}

async function* boundedInput(source: AsyncIterable<Buffer | Uint8Array>, limit: number, chunkBytes: number): AsyncGenerator<Buffer> {
  let bytesSeen = 0;
  for await (const input of source) {
    const chunk = Buffer.isBuffer(input) ? input : Buffer.from(input);
    if (chunk.length > limit - bytesSeen) throw new EncryptionError(`[PipeX] Encryption input exceeds ${limit} bytes`);
    bytesSeen += chunk.length;
    for (let offset = 0; offset < chunk.length; offset += chunkBytes) {
      yield chunk.subarray(offset, offset + chunkBytes);
    }
  }
}

async function readHeader(source: AsyncGenerator<Buffer>, bytes: number) {
  const header = Buffer.alloc(bytes);
  let offset = 0;
  while (offset < bytes) {
    const part = await source.next();
    if (part.done) throw new AuthenticationError();
    const copied = part.value.copy(header, offset);
    offset += copied;
    if (offset === bytes) return { header, remainder: part.value.subarray(copied) };
  }
  throw new AuthenticationError();
}

/** Recipient-key encryption using a fixed KEM suite and framed AES-256-GCM. */
export class PostQuantumEncryptionPlugin extends BasePlugin {
  public readonly name = 'post-quantum-encryption';
  public readonly version = '1.0.0';
  readonly #algorithm: PostQuantumEncryptionAlgorithm;
  readonly #publicKey: webcrypto.CryptoKey | undefined;
  readonly #privateKey: webcrypto.CryptoKey | undefined;
  readonly #frameSizeBytes: number | undefined;
  readonly #prefix: Buffer;
  readonly #headerBytes: number;
  readonly #associatedDataBinding?: Buffer;

  constructor(options: PostQuantumEncryptionOptions) {
    super();
    const algorithm = options?.algorithm;
    if (!algorithm || !Object.hasOwn(SUITES, algorithm)) {
      throw new UnsupportedAlgorithmError({ transformName: 'post-quantum-encryption', stage: 'configuration' });
    }
    if (!supportsPostQuantumEncryption(algorithm)) {
      throw new EncryptionError('[PipeX] Post-quantum encryption requires Node.js WebCrypto KEM support');
    }
    const { publicKey, privateKey, frameSizeBytes } = options;
    if (publicKey === undefined && privateKey === undefined) {
      throw new EncryptionError('[PipeX] Post-quantum encryption requires a recipient public or private key');
    }
    if (publicKey !== undefined) assertKey(publicKey, algorithm, 'public');
    if (privateKey !== undefined) assertKey(privateKey, algorithm, 'private');
    if (frameSizeBytes !== undefined && (!Number.isSafeInteger(frameSizeBytes) || frameSizeBytes < 1 || frameSizeBytes > 0xffff_ffff)) {
      throw new EncryptionError('[PipeX] Invalid encryption frame size');
    }
    const suite = SUITES[algorithm];
    this.#algorithm = algorithm;
    this.#publicKey = publicKey;
    this.#privateKey = privateKey;
    this.#frameSizeBytes = frameSizeBytes;
    this.#prefix = Buffer.concat([MAGIC, Buffer.from([VERSION, suite.id])]);
    this.#headerBytes = PREFIX_BYTES + suite.ciphertextBytes;
    this.#associatedDataBinding = digestAssociatedData(options.associatedData);
  }

  public override get reversible(): boolean {
    return this.#privateKey !== undefined;
  }

  #formatOptions(key: Buffer, header: Buffer): EncryptionFormatOptions {
    return {
      algorithm: 'aes-256-gcm',
      key,
      keyContext: header,
      associatedDataBinding: this.#associatedDataBinding,
      frameSizeBytes: this.#frameSizeBytes,
      allowLegacyDecrypt: false,
    };
  }

  async #encapsulate() {
    if (!this.#publicKey) throw new EncryptionError('[PipeX] Encryption requires the recipient public key');
    const result = await subtle.encapsulateBits(this.#algorithm, this.#publicKey).catch(() => {
      throw new EncryptionError('[PipeX] Post-quantum key encapsulation failed');
    });
    const key = Buffer.from(result.sharedKey);
    if (key.length !== 32 || result.ciphertext.byteLength !== this.#headerBytes - PREFIX_BYTES) {
      key.fill(0);
      throw new EncryptionError('[PipeX] Unexpected WebCrypto KEM output');
    }
    const header = Buffer.concat([this.#prefix, Buffer.from(result.ciphertext)], this.#headerBytes);
    return { header, key };
  }

  async #decapsulate(header: Buffer<ArrayBuffer>) {
    if (!this.#privateKey) throw new EncryptionError('[PipeX] Decryption requires the recipient private key');
    if (header.length !== this.#headerBytes || !header.subarray(0, PREFIX_BYTES).equals(this.#prefix)) {
      throw new AuthenticationError();
    }
    const secret = await subtle.decapsulateBits(this.#algorithm, this.#privateKey, header.subarray(PREFIX_BYTES)).catch(() => {
      throw new AuthenticationError();
    });
    return Buffer.from(secret);
  }

  public override async process(data: Buffer, context: ProcessorContext): Promise<Buffer> {
    throwIfAborted(context?.signal);
    const limits = outputLimits(context, this.#headerBytes);
    planEncryption(data.length, this.#frameSizeBytes, limits);
    const { key, header } = await this.#encapsulate();
    try {
      throwIfAborted(context?.signal);
      const framed = encryptBuffer(data, this.#formatOptions(key, header), limits);
      return Buffer.concat([header, framed]);
    } finally {
      key.fill(0);
    }
  }

  public override async reverse(data: Buffer, context: ProcessorContext): Promise<Buffer> {
    throwIfAborted(context?.signal);
    const maxInputBytes = pluginInputLimit(context);
    if (data.length > maxInputBytes) throw new EncryptionError(`[PipeX] Decryption input exceeds ${maxInputBytes} bytes`);
    const header = Buffer.from(data.subarray(0, this.#headerBytes));
    const key = await this.#decapsulate(header);
    try {
      throwIfAborted(context?.signal);
      return decryptBuffer(data.subarray(this.#headerBytes), this.#formatOptions(key, header), context);
    } finally {
      key.fill(0);
    }
  }

  public createStream(mode: 'compress' | 'decompress', context?: StreamPluginContext): Duplex {
    throwIfAborted(context?.signal);
    // Destroying the writable side wakes an idle header read on all supported Node versions.
    const input = new PassThrough();
    const output = Readable.from(this.#transform(input, mode, context), { objectMode: false, highWaterMark: 1 });
    const stream = Duplex.from({ writable: input, readable: output } as unknown as NodeJS.ReadWriteStream);
    stream.once('close', () => {
      input.destroy();
      output.destroy();
    });
    return context?.signal ? addAbortSignal(context.signal, stream) : stream;
  }

  async *#transform(
    source: PassThrough,
    mode: 'compress' | 'decompress',
    context?: StreamPluginContext,
  ): AsyncGenerator<Buffer> {
    const encrypting = mode === 'compress';
    const limits = encrypting ? outputLimits(context, this.#headerBytes) : context;
    const chunkBytes = encrypting
      ? Math.min(STREAM_CHUNK_BYTES, planEncryption(0, this.#frameSizeBytes, limits).frameSizeBytes)
      : STREAM_CHUNK_BYTES;
    const input = boundedInput(source, pluginInputLimit(context), chunkBytes);
    let key: Buffer | undefined;
    try {
      throwIfAborted(context?.signal);
      let header: Buffer<ArrayBuffer>;
      let remainder: Buffer | undefined;
      if (encrypting) {
        const pending = this.#encapsulate();
        context?.track?.(pending);
        ({ header, key } = await pending);
      } else {
        ({ header, remainder } = await readHeader(input, this.#headerBytes));
        throwIfAborted(context?.signal);
        const pending = this.#decapsulate(header);
        context?.track?.(pending);
        key = await pending;
      }
      throwIfAborted(context?.signal);

      const options = this.#formatOptions(key, header);
      async function* payload() {
        if (remainder?.length) yield remainder;
        yield* input;
      }
      const framed = encrypting ? createEncryptionStream(options, limits) : createDecryptionStream(options, limits);
      try {
        if (encrypting) yield header;
        const transformed = compose(Readable.from(payload(), { objectMode: false, highWaterMark: 1 }), framed);
        // A pending generator read must settle before compose can finish teardown.
        framed.once('error', error => source.destroy(error));
        if (context?.signal) addAbortSignal(context.signal, transformed);
        try {
          for await (const output of transformed) yield output;
        } finally {
          transformed.destroy();
        }
      } finally {
        framed.destroy();
      }
    } finally {
      key?.fill(0);
      try { await input.return(undefined); } catch { /* preserve the primary stream error */ }
    }
  }
}
