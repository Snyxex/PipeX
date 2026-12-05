import { InvalidKeyError } from '../core/errors.js';
import { awaitOperation, throwIfAborted } from '../core/operations.js';
import { EncryptionPlugin } from './encryption.js';
import { KmsEncryptionPlugin } from './kms_encryption.js';
import { PostQuantumEncryptionPlugin } from './postQuantumEncryption.js';

type ResolvedEncryption = EncryptionPlugin | PostQuantumEncryptionPlugin | KmsEncryptionPlugin;

/** Maps an application-owned key version to a configured encryption plugin. */
export type EncryptionKeyResolver = (
  keyVersion: string,
  signal?: AbortSignal,
) => ResolvedEncryption | undefined | Promise<ResolvedEncryption | undefined>;

/** Select encryption using a version from trusted application metadata. */
export async function resolveEncryptionPlugin(
  keyVersion: string,
  resolver: EncryptionKeyResolver,
  signal?: AbortSignal,
): Promise<ResolvedEncryption> {
  throwIfAborted(signal);
  if (typeof keyVersion !== 'string' || !keyVersion.trim()) throw new InvalidKeyError();
  const plugin = await awaitOperation(Promise.resolve(resolver(keyVersion, signal)), signal);
  throwIfAborted(signal);
  if (!(plugin instanceof EncryptionPlugin || plugin instanceof PostQuantumEncryptionPlugin || plugin instanceof KmsEncryptionPlugin)) {
    throw new InvalidKeyError();
  }
  return plugin;
}
