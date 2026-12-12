import { createRequire } from 'node:module';

const binding: {
  identityBuffer(input: Buffer, maxInputBytes: number, maxOutputBytes: number): Buffer;
} = createRequire(import.meta.url)('../target/pipex_napi.node');

export function identityBuffer(input: Buffer, maxInputBytes: number, maxOutputBytes: number): Buffer {
  if (!Buffer.isBuffer(input)) throw new TypeError('Expected a Buffer');
  return binding.identityBuffer(input, maxInputBytes, maxOutputBytes);
}
