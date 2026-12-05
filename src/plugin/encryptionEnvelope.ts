import { types } from 'node:util';

export type EncryptionAlgorithm = 'aes-256-gcm' | 'chacha20-poly1305';

export const PXAE = { magic: Buffer.from('PXAE'), version: 1, headerBytes: 28 } as const;
export const PXAE_ALGORITHMS: Readonly<Record<number, EncryptionAlgorithm>> = {
  1: 'aes-256-gcm',
  2: 'chacha20-poly1305',
};

export const PXKM = { magic: Buffer.from('PXKM'), version: 1, algorithmId: 1, ivBytes: 12, headerBytes: 28 } as const;

export const PXKQ = { magic: Buffer.from('PXKQ'), version: 1, prefixBytes: 6 } as const;
export const POST_QUANTUM_SUITES = {
  'ML-KEM-768': { id: 1, ciphertextBytes: 1088 },
  'MLKEM768-X25519': { id: 2, ciphertextBytes: 1120 },
  'ML-KEM-512': { id: 3, ciphertextBytes: 768 },
  'ML-KEM-1024': { id: 4, ciphertextBytes: 1568 },
} as const;
export type PostQuantumEncryptionAlgorithm = keyof typeof POST_QUANTUM_SUITES;

export type EncryptionEnvelopeInfo =
  | { readonly format: 'PXAE'; readonly version: 1; readonly algorithm: EncryptionAlgorithm }
  | { readonly format: 'PXKM'; readonly version: 1; readonly algorithm: 'aes-256-gcm' }
  | { readonly format: 'PXKQ'; readonly version: 1; readonly algorithm: PostQuantumEncryptionAlgorithm };

/** Identifies a supported versioned envelope from its header without authenticating it. */
export function inspectEncryptionEnvelope(data: Uint8Array): EncryptionEnvelopeInfo | undefined {
  if (!types.isUint8Array(data) || data.byteLength < 6) return undefined;
  const bytes = Buffer.from(data.buffer, data.byteOffset, data.byteLength);
  const magic = bytes.subarray(0, 4);
  const version = bytes.readUInt8(4);
  const algorithmId = bytes.readUInt8(5);

  if (magic.equals(PXAE.magic) && version === PXAE.version && bytes.length >= PXAE.headerBytes) {
    const algorithm = PXAE_ALGORITHMS[algorithmId];
    if (algorithm && bytes.readUInt16BE(6) === 0 && bytes.readUInt32BE(8) > 0) {
      return { format: 'PXAE', version, algorithm };
    }
  }
  if (magic.equals(PXKM.magic) && version === PXKM.version && bytes.length >= PXKM.headerBytes
    && algorithmId === PXKM.algorithmId && bytes.readUInt16BE(6) === 0 && bytes.readUInt32BE(8) > 0) {
    return { format: 'PXKM', version, algorithm: 'aes-256-gcm' };
  }
  if (magic.equals(PXKQ.magic) && version === PXKQ.version) {
    for (const algorithm of Object.keys(POST_QUANTUM_SUITES) as PostQuantumEncryptionAlgorithm[]) {
      const suite = POST_QUANTUM_SUITES[algorithm];
      if (algorithmId === suite.id && bytes.length >= PXKQ.prefixBytes + suite.ciphertextBytes) {
        return { format: 'PXKQ', version, algorithm };
      }
    }
  }
  return undefined;
}
