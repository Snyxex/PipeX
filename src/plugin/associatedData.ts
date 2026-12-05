import { createHash } from 'node:crypto';
import { types } from 'node:util';
import { EncryptionError } from '../core/errors.js';

const MAX_ASSOCIATED_DATA_BYTES = 64 * 1024;
const DOMAIN = 'PipeX associated data v1\0';

/** Snapshot optional caller-owned bytes into a fixed-length, domain-separated binding. */
export function digestAssociatedData(data?: Uint8Array): Buffer | undefined {
  if (data === undefined) return undefined;
  if (!types.isUint8Array(data) || data.byteLength > MAX_ASSOCIATED_DATA_BYTES) {
    throw new EncryptionError('[PipeX] Associated data must be a Uint8Array of at most 65536 bytes');
  }
  return createHash('sha512').update(DOMAIN).update(data).digest();
}

export function bindAssociatedData(header: Buffer, binding?: Buffer): Buffer {
  return binding ? Buffer.concat([header, binding]) : header;
}
