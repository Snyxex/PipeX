import assert from 'node:assert/strict';
import { randomBytes, webcrypto } from 'node:crypto';
import { Readable, Writable } from 'node:stream';
import test from 'node:test';
import { DataEngine, EncryptionPlugin, PostQuantumEncryptionPlugin, postQuantumTlsOptions, supportsPostQuantumEncryption } from '../../dist/index.mjs';

const strict = () => new DataEngine({}, { requirePostQuantum: true });
const sink = () => new Writable({ write(_chunk, _encoding, done) { done(); } });

test('required PQ TLS pins a single hybrid group and ML-DSA handshake signatures', {
  skip: process.env.PIPEX_REQUIRE_POST_QUANTUM !== '1',
}, () => {
  assert.deepEqual(postQuantumTlsOptions({ requirePostQuantumAuthentication: true }), {
    minVersion: 'TLSv1.3', maxVersion: 'TLSv1.3', ecdhCurve: 'X25519MLKEM768', sigalgs: 'mldsa65:mldsa87:mldsa44',
  });
});

test('required post-quantum mode blocks classical encryption and raw serialization', async () => {
  const engine = await DataEngine.fromConfig({ requirePostQuantum: true });
  assert.deepEqual(engine.preflight({ target: 'binary' }).issues, [{ code: 'POST_QUANTUM_ENCRYPTION_REQUIRED' }]);
  await assert.rejects(engine.binary.run('plaintext'), /POST_QUANTUM_ENCRYPTION_REQUIRED/);
  await assert.rejects(engine.stream.pipe(Readable.from(['plaintext']), sink()), /POST_QUANTUM_ENCRYPTION_REQUIRED/);
  assert.throws(() => engine.stream.into(sink()), /POST_QUANTUM_ENCRYPTION_REQUIRED/);
  await assert.rejects(engine.file.process('input', 'output'), /POST_QUANTUM_ENCRYPTION_REQUIRED/);
  assert.throws(() => engine.binary.pack('plaintext'), /Serialization-only/);
  assert.throws(() => engine.stream.unpack(), /Serialization-only/);
  await assert.rejects(engine.file.pack('input', 'output'), /Serialization-only/);
  assert.throws(() => engine.setDlq(sink()), /Failure sinks/);
  engine.use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: randomBytes(32) }));
  await assert.rejects(engine.binary.run('plaintext'), /CLASSICAL_ENCRYPTION_FORBIDDEN/);
});

test('required post-quantum mode accepts a PQ pipeline and rejects a classic packet', {
  skip: !supportsPostQuantumEncryption('ML-KEM-768'),
}, async () => {
  const algorithm = 'ML-KEM-768';
  const keys = await webcrypto.subtle.generateKey(algorithm, false, ['encapsulateBits', 'decapsulateBits']);
  const engine = strict().use(new PostQuantumEncryptionPlugin({ algorithm, ...keys }));
  assert.equal(engine.preflight({ target: 'binary' }).ok, true);
  const encrypted = await engine.binary.run('protected');
  assert.equal(await engine.binary.undo(encrypted), 'protected');
  const classic = new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key: randomBytes(32) }));
  const legacy = await classic.binary.run('classic');
  await assert.rejects(engine.binary.undo(legacy, { expectedType: 'string' }));
});
