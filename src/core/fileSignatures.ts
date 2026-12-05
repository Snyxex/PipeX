import { constants, createSign, createVerify, type KeyObject } from 'node:crypto';
import { addAbortSignal } from 'node:stream';
import { openFileSource } from './secureFiles.js';
import { throwIfAborted } from './operations.js';

const pss = { padding: constants.RSA_PKCS1_PSS_PADDING, saltLength: constants.RSA_PSS_SALTLEN_DIGEST };

async function hashFile(
  input: string,
  allowedRoot: string,
  digest: ReturnType<typeof createSign> | ReturnType<typeof createVerify>,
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

/** Signs the exact file bytes with a caller-provided private RSA key. */
export async function signFile(input: string, key: KeyObject, allowedRoot: string, signal?: AbortSignal): Promise<Buffer> {
  if (key.type !== 'private' || key.asymmetricKeyType !== 'rsa') throw new TypeError('[PipeX] Expected a private RSA key');
  const digest = createSign('sha256');
  await hashFile(input, allowedRoot, digest, signal);
  return digest.sign({ ...pss, key });
}

/** Verifies a detached RSA-PSS signature with a trusted public key. */
export async function verifyFileSignature(
  input: string, signature: Buffer, key: KeyObject, allowedRoot: string, signal?: AbortSignal,
): Promise<boolean> {
  if (key.type !== 'public' || key.asymmetricKeyType !== 'rsa') throw new TypeError('[PipeX] Expected a public RSA key');
  const expected = Buffer.from(signature);
  const digest = createVerify('sha256');
  await hashFile(input, allowedRoot, digest, signal);
  return digest.verify({ ...pss, key }, expected);
}
