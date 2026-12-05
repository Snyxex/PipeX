import { createSecureContext } from 'node:tls';

/**
 * Restricts Node TLS to the RFC 10024 X25519MLKEM768 group.
 * Apply the returned options to each endpoint and configure peer authentication separately.
 */
export function postQuantumTlsOptions({ requirePostQuantumAuthentication = false }: {
  readonly requirePostQuantumAuthentication?: boolean;
} = {}) {
  if (typeof requirePostQuantumAuthentication !== 'boolean') throw new TypeError('[PipeX] Invalid TLS authentication policy');
  const options = Object.freeze({
    minVersion: 'TLSv1.3',
    maxVersion: 'TLSv1.3',
    ecdhCurve: 'X25519MLKEM768',
    ...(requirePostQuantumAuthentication ? { sigalgs: 'mldsa65:mldsa87:mldsa44' } : {}),
  } as const);
  // Fail during configuration if this runtime cannot enforce the group.
  createSecureContext(options);
  return options;
}
