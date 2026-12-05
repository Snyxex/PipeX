import * as zlib from 'node:zlib';
import { promisify } from 'node:util';
import { compose, Duplex, PassThrough, pipeline, Readable, Transform, type TransformCallback } from 'node:stream';
import { BasePlugin } from '../core/plugin.js';
import { CompressionError, UnsupportedAlgorithmError } from '../core/errors.js';
import { buildByteLimitTransform } from '../core/core.js';
import { pluginInputLimit, pluginOutputLimit } from '../core/resourceLimits.js';
import type { ProcessorContext, StreamPluginContext } from '../core/types.js';

export type CompressionType = 'gzip' | 'brotli' | 'zstd' | 'none';

/** Gzip level is validated at runtime to be within 0–9. */
export interface GzipCompressionOptions { readonly type: 'gzip'; readonly level?: number; }
/** Brotli quality is validated at runtime to be within 0–11. */
export interface BrotliCompressionOptions { readonly type: 'brotli'; readonly level?: number; }
/** Zstandard level is validated at runtime to be within 1–22. */
export interface ZstdCompressionOptions {
  readonly type: 'zstd';
  readonly level?: number;
  readonly dictionary?: Buffer;
}
/** Pass-through compression never accepts a level option. */
export interface NoCompressionOptions { readonly type: 'none'; readonly level?: never; }
/** Algorithm-discriminated compression configuration. */
export type CompressionOptions = GzipCompressionOptions | BrotliCompressionOptions | ZstdCompressionOptions | NoCompressionOptions;

const TYPE_BYTE_MAP: Record<CompressionType, number> = {
  'none':   0,
  'gzip':   1,
  'brotli': 2,
  'zstd':   3,
};

const ID_TO_TYPE: Record<number, CompressionType> = {
  0: 'none',
  1: 'gzip',
  2: 'brotli',
  3: 'zstd',
};
const {
  gzip, gunzip, createGzip, createGunzip,
  brotliCompress, brotliDecompress, createBrotliCompress, createBrotliDecompress,
  constants: zlibConstants,
} = zlib;
const gzipAsync = promisify(gzip);
const gunzipAsync = promisify(gunzip);
const brotliCompressAsync = promisify(brotliCompress);
const brotliDecompressAsync = promisify(brotliDecompress);
const zstdCompressAsync = typeof zlib.zstdCompress === 'function' ? promisify(zlib.zstdCompress) : undefined;
const zstdDecompressAsync = typeof zlib.zstdDecompress === 'function' ? promisify(zlib.zstdDecompress) : undefined;
const ZSTD_WINDOW_LOG = 23;

/** Availability includes Node's fixes for truncated input and fragmented frames. */
export function supportsZstdCompression(): boolean {
  const [major = 0, minor = 0] = process.versions.node.split('.').map(Number);
  const supportedVersion = (major === 24 && minor >= 22) || (major === 26 && minor >= 10) || major > 26;
  return supportedVersion && zstdCompressAsync !== undefined && zstdDecompressAsync !== undefined
    && typeof zlib.createZstdCompress === 'function' && typeof zlib.createZstdDecompress === 'function';
}

function assertZstdSupport(stage: 'configuration' | 'decompress'): void {
  if (!supportsZstdCompression()) throw new UnsupportedAlgorithmError({ transformName: 'compression', stage });
}

function zstdCompressionParams(level = 3) {
  return {
    [zlibConstants.ZSTD_c_compressionLevel]: level,
    [zlibConstants.ZSTD_c_windowLog]: ZSTD_WINDOW_LOG,
    [zlibConstants.ZSTD_c_checksumFlag]: 1,
  };
}

function zstdDecompressionOptions(maxOutputLength: number, dictionary?: Buffer): zlib.ZstdOptions {
  return { maxOutputLength, dictionary, params: { [zlibConstants.ZSTD_d_windowLogMax]: ZSTD_WINDOW_LOG } };
}

function createDecompressor(type: CompressionType, maxOutputBytes: number, dictionary?: Buffer): Transform {
  switch (type) {
    case 'gzip': return createGunzip();
    case 'brotli': return createBrotliDecompress();
    case 'zstd':
      assertZstdSupport('decompress');
      return zlib.createZstdDecompress(zstdDecompressionOptions(maxOutputBytes, dictionary));
    case 'none': return new PassThrough();
  }
}

/**
 * CompressionPlugin — Standard library plugin for Gzip, Brotli and Zstandard.
 * Prepends a 1-byte header to identify the compression type.
 */
export class CompressionPlugin extends BasePlugin {
  public readonly name = 'compression';
  public readonly version = '3.0.0';
  readonly #dictionary?: Buffer;

  constructor(protected override options: CompressionOptions) {
    super(options);
    if (!Object.hasOwn(TYPE_BYTE_MAP, options.type)) throw new UnsupportedAlgorithmError({ transformName: 'compression', stage: 'configuration' });
    if (options.type === 'zstd') assertZstdSupport('configuration');
    if (options.type === 'zstd' && options.dictionary !== undefined) {
      if (!Buffer.isBuffer(options.dictionary) || options.dictionary.length === 0 || options.dictionary.length > 1024 * 1024) {
        throw new CompressionError({ transformName: 'compression', stage: 'configuration' });
      }
      this.#dictionary = Buffer.from(options.dictionary);
    }
    if (options.level !== undefined && !Number.isInteger(options.level)) {
      throw new CompressionError({ transformName: 'compression' });
    }
    if (options.type === 'gzip' && options.level !== undefined && (options.level < 0 || options.level > 9)) {
      throw new CompressionError({ transformName: 'compression' });
    }
    if (options.type === 'brotli' && options.level !== undefined && (options.level < 0 || options.level > 11)) {
      throw new CompressionError({ transformName: 'compression' });
    }
    if (options.type === 'zstd' && options.level !== undefined && (options.level < 1 || options.level > 22)) {
      throw new CompressionError({ transformName: 'compression' });
    }
    if (options.type === 'none' && options.level !== undefined) {
      throw new CompressionError({ transformName: 'compression' });
    }
  }

  public override async process(data: Buffer, ctx: ProcessorContext): Promise<Buffer> {
    const maxInputBytes = pluginInputLimit(ctx);
    const maxOutputBytes = pluginOutputLimit(ctx);
    if (data.length > maxInputBytes) throw new CompressionError({ transformName: 'compression', stage: 'input' });
    const { type, level } = this.options;
    const header = Buffer.from([TYPE_BYTE_MAP[type]]);
    if (data.length > maxOutputBytes - header.length && type === 'none') {
      throw new CompressionError({ transformName: 'compression', stage: 'output' });
    }
    if (maxOutputBytes <= header.length && type !== 'none') {
      throw new CompressionError({ transformName: 'compression', stage: 'output' });
    }

    let compressed: Buffer;
    if (type === 'gzip') {
      compressed = await gzipAsync(data, { level: level ?? 6, maxOutputLength: maxOutputBytes - header.length });
    } else if (type === 'brotli') {
      compressed = await brotliCompressAsync(data, {
        params: { [zlibConstants.BROTLI_PARAM_QUALITY]: level ?? 11 },
        maxOutputLength: maxOutputBytes - header.length,
      });
    } else if (type === 'zstd') {
      assertZstdSupport('configuration');
      compressed = await zstdCompressAsync!(data, {
        params: zstdCompressionParams(level),
        dictionary: this.#dictionary,
        pledgedSrcSize: data.length,
        maxOutputLength: maxOutputBytes - header.length,
      });
    } else {
      compressed = data;
    }

    return Buffer.concat([header, compressed]);
  }

  public override async reverse(data: Buffer, ctx: ProcessorContext): Promise<Buffer> {
    const maxInputBytes = pluginInputLimit(ctx);
    const maxOutputBytes = pluginOutputLimit(ctx);
    if (data.length > maxInputBytes) throw new CompressionError({ transformName: 'compression', stage: 'input' });
    if (data.length < 1) throw new CompressionError({ transformName: 'compression' });
    
    const typeId = data.readUInt8(0);
    const type = ID_TO_TYPE[typeId];
    const payload = data.subarray(1);

    if (type === 'gzip') {
      const out = await gunzipAsync(payload, { maxOutputLength: maxOutputBytes });
      return out;
    }
    if (type === 'brotli') {
      const out = await brotliDecompressAsync(payload, { maxOutputLength: maxOutputBytes });
      return out;
    }
    if (type === 'zstd') {
      assertZstdSupport('decompress');
      return zstdDecompressAsync!(payload, zstdDecompressionOptions(maxOutputBytes, this.#dictionary));
    }
    if (type !== 'none') throw new UnsupportedAlgorithmError({ transformName: 'compression', stage: 'configuration' });
    if (payload.length > maxOutputBytes) throw new CompressionError({ transformName: 'compression', stage: 'output' });
    return payload;
  }

  public createStream(mode: 'compress' | 'decompress', context?: StreamPluginContext): Duplex {
    const { type, level } = this.options;
    const maxInputBytes = pluginInputLimit(context);
    const maxOutputBytes = pluginOutputLimit(context);

    if (mode === 'compress') {
      let compressor: Transform;
      switch (type) {
        case 'gzip': compressor = createGzip({ level: level ?? 6 }); break;
        case 'brotli': compressor = createBrotliCompress({ params: { [zlibConstants.BROTLI_PARAM_QUALITY]: level ?? 11 } }); break;
        case 'zstd':
          assertZstdSupport('configuration');
          compressor = zlib.createZstdCompress({ params: zstdCompressionParams(level), dictionary: this.#dictionary });
          break;
        case 'none': compressor = new PassThrough(); break;
      }
      let headerSent = false;
      const prependHeader = new Transform({
        transform(chunk: Buffer, _enc: BufferEncoding, cb: TransformCallback) {
          if (!headerSent) {
            headerSent = true;
            this.push(Buffer.from([TYPE_BYTE_MAP[type]]));
          }
          cb(null, chunk);
        },
        flush(cb: TransformCallback) {
          if (!headerSent) this.push(Buffer.from([TYPE_BYTE_MAP[type]]));
          cb();
        },
      });
      return compose(
        buildByteLimitTransform(maxInputBytes, 'compression input'),
        compressor,
        prependHeader,
        buildByteLimitTransform(maxOutputBytes, 'compression output'),
      );
    }

    const input = new PassThrough();
    const dictionary = this.#dictionary;
    const decoded = Readable.from((async function* () {
      const iterator = input[Symbol.asyncIterator]();
      let first: Buffer | undefined;
      let inputBytes = 0;
      let outputBytes = 0;
      while (!first) {
        const next = await iterator.next();
        if (next.done) throw new CompressionError({ transformName: 'compression' });
        const chunk = Buffer.isBuffer(next.value) ? next.value : Buffer.from(next.value);
        if (chunk.length > maxInputBytes - inputBytes) {
          throw new CompressionError({ transformName: 'compression', stage: 'input' });
        }
        inputBytes += chunk.length;
        if (chunk.length > 0) first = chunk;
      }

      const detectedType = ID_TO_TYPE[first.readUInt8(0)];
      if (!detectedType) throw new UnsupportedAlgorithmError({ transformName: 'compression', stage: 'decompress' });
      const decompressor = createDecompressor(detectedType, maxOutputBytes, dictionary);

      async function* payload(): AsyncGenerator<Buffer> {
        const remainder = first!.subarray(1);
        if (remainder.length > 0) yield remainder;
        while (true) {
          const next = await iterator.next();
          if (next.done) return;
          const chunk = Buffer.isBuffer(next.value) ? next.value : Buffer.from(next.value);
          if (chunk.length > maxInputBytes - inputBytes) {
            throw new CompressionError({ transformName: 'compression', stage: 'input' });
          }
          inputBytes += chunk.length;
          if (chunk.length > 0) yield chunk;
        }
      }

      // Wake a pending input read before pipeline tears down the payload iterator.
      decompressor.once('error', error => input.destroy(error));
      pipeline(Readable.from(payload(), { objectMode: false, highWaterMark: 1 }), decompressor, error => {
        if (error) input.destroy(error);
      });
      try {
        for await (const chunk of decompressor) {
          const output = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
          if (output.length > maxOutputBytes - outputBytes) {
            throw new CompressionError({ transformName: 'compression', stage: 'output' });
          }
          outputBytes += output.length;
          yield output;
        }
      } catch (error) {
        input.destroy(error instanceof Error ? error : undefined);
        throw error;
      } finally {
        input.destroy();
        decompressor.destroy();
        try { await iterator.return?.(); } catch { /* preserve the primary stream error */ }
      }
    })(), { objectMode: false, highWaterMark: 1 });
    const stream = Duplex.from({ writable: input, readable: decoded } as unknown as NodeJS.ReadWriteStream);
    stream.once('close', () => {
      input.destroy();
      decoded.destroy();
    });
    return stream;
  }
}
