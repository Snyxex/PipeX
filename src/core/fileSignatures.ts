import { constants, createHash, createSign, createVerify, sign, verify, type KeyObject } from 'node:crypto';
import { addAbortSignal } from 'node:stream';
import { openFileSource } from './secureFiles.js';
import { awaitOperation, throwIfAborted } from './operations.js';

const pss = { padding: constants.RSA_PKCS1_PSS_PADDING, saltLength: constants.RSA_PSS_SALTLEN_DIGEST };
const pqContext = Buffer.from('PipeX detached file signature v1 SHA-512');

export interface FileSignatureOptions {
  readonly signal?: AbortSignal;
  readonly requirePostQuantum?: boolean;
}

function signatureOptions(options?: AbortSignal | FileSignatureOptions): FileSignatureOptions {
  if (options instanceof AbortSignal) return { signal: options };
  if (options?.requirePostQuantum !== undefined && typeof options.requirePostQuantum !== 'boolean') {
    throw new TypeError('[PipeX] Invalid requirePostQuantum setting');
  }
  return options ?? {};
}

function assertSignatureKey(key: KeyObject, role: 'private' | 'public'): void {
  const type = key.asymmetricKeyType;
  if (key.type !== role || !type || (type !== 'rsa' && !/^(?:ml-dsa-(?:44|65|87)|slh-dsa-(?:sha2|shake)-(?:128|192|256)[fs])$/.test(type))) {
    throw new TypeError(`[PipeX] Expected a ${role} RSA, ML-DSA or SLH-DSA key`);
  }
}

async function hashFile(
  input: string,
  allowedRoot: string,
  digest: { update(data: Buffer): unknown },
  signal?: AbortSignal,
) {
  throwIfAborted(signal);
  const session = openFileSource(input, allowedRoot);
  try {
    if (signal) addAbortSignal(signal, session.source);
    for await (const chunk of session.source) digest.update(chunk);
    throwIfAborted(signal);
  } finally { await session.dispose(); }
}

/** Creates a detached signature using the supplied private key. */
export async function signFile(
  input: string, key: KeyObject, allowedRoot: string, options?: AbortSignal | FileSignatureOptions,
): Promise<Buffer> {
  const { signal, requirePostQuantum } = signatureOptions(options);
  assertSignatureKey(key, 'private');
  if (requirePostQuantum && key.asymmetricKeyType === 'rsa') throw new TypeError('[PipeX] Post-quantum signing key required');
  if (key.asymmetricKeyType !== 'rsa') {
    const hash = createHash('sha512');
    await hashFile(input, allowedRoot, hash, signal);
    throwIfAborted(signal);
    return awaitOperation(new Promise<Buffer>((resolve, reject) => {
      sign(null, hash.digest(), { key, context: pqContext }, (error, signature) => {
        if (error) reject(error);
        else resolve(signature);
      });
    }), signal);
  }
  const digest = createSign('sha256');
  await hashFile(input, allowedRoot, digest, signal);
  return digest.sign({ ...pss, key });
}

/** Verifies a detached signature with a trusted public key. */
export async function verifyFileSignature(
  input: string, signature: Buffer, key: KeyObject, allowedRoot: string, options?: AbortSignal | FileSignatureOptions,
): Promise<boolean> {
  const { signal, requirePostQuantum } = signatureOptions(options);
  assertSignatureKey(key, 'public');
  if (requirePostQuantum && key.asymmetricKeyType === 'rsa') throw new TypeError('[PipeX] Post-quantum verification key required');
  const expected = Buffer.from(signature);
  if (key.asymmetricKeyType !== 'rsa') {
    const hash = createHash('sha512');
    await hashFile(input, allowedRoot, hash, signal);
    throwIfAborted(signal);
    return awaitOperation(new Promise<boolean>((resolve, reject) => {
      verify(null, hash.digest(), { key, context: pqContext }, expected, (error, valid) => {
        if (error) reject(error);
        else resolve(valid);
      });
    }), signal);
  }
  const digest = createVerify('sha256');
  await hashFile(input, allowedRoot, digest, signal);
  return digest.verify({ ...pss, key }, expected);
}
