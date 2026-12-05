import assert from 'node:assert/strict';
import { randomBytes, webcrypto } from 'node:crypto';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Readable, Writable } from 'node:stream';
import { finished, pipeline } from 'node:stream/promises';
import test from 'node:test';
import { DataEngine, PostQuantumEncryptionPlugin, supportsPostQuantumEncryption as supports } from '../../dist/index.mjs';
import { PostQuantumEncryptionPlugin as EncryptionExport } from '../../dist/encryption.mjs';

const { subtle } = webcrypto;
const context = { requestId: 'post-quantum-test', timestamp: 0, metadata: {} };
const suites = ['ML-KEM-512', 'ML-KEM-768', 'ML-KEM-1024', 'MLKEM768-X25519'];
const keys = algorithm => subtle.generateKey(algorithm, false, ['encapsulateBits', 'decapsulateBits']);
const compatibility = JSON.parse(await readFile(new URL('../fixtures/encryption-compatibility.json', import.meta.url), 'utf8'));
const split = bytes => Array.from({ length: Math.ceil(bytes.length / 17) }, (_, index) =>
  bytes.subarray(index * 17, index * 17 + 17));

async function collect(engine, chunks, reverse = false, options) {
  const output = [];
  const destination = new Writable({
    highWaterMark: 1,
    write(chunk, _, callback) {
      output.push(Buffer.from(chunk));
      setImmediate(callback);
    },
  });
  await engine.stream.pipe(Readable.from(chunks), destination, reverse, options);
  return Buffer.concat(output);
}

if (process.env.PIPEX_REQUIRE_POST_QUANTUM === '1') {
  test('the CI runtime must provide all four native KEM suites', () => {
    for (const algorithm of suites) {
      assert.ok(supports(algorithm), `${process.version} must support ${algorithm} for this CI stage`);
    }
  });
}

for (const algorithm of suites) {
  test(`${algorithm} is an opt-in encryption export`, () => {
    assert.equal(PostQuantumEncryptionPlugin, EncryptionExport);
    if (!supports(algorithm)) {
      assert.throws(() => new PostQuantumEncryptionPlugin({ algorithm }), /WebCrypto KEM support/);
    }
  });

  if (compatibility.pxkq.packets[algorithm]) test(`${algorithm} reads the fixed PXKQ v1 packet in binary and fragmented streams`, { skip: !supports(algorithm) }, async () => {
    const { testSeedBytes, testSeedFill, packet } = compatibility.pxkq.packets[algorithm];
    const privateKey = await subtle.importKey(
      'raw-seed', Buffer.alloc(testSeedBytes, testSeedFill), algorithm, false, ['decapsulateBits'],
    );
    const plugin = new PostQuantumEncryptionPlugin({ algorithm, privateKey });
    const ciphertext = Buffer.from(packet, 'base64');
    const plaintext = Buffer.from(compatibility.plaintext);
    assert.deepEqual(await plugin.reverse(ciphertext, context), plaintext);
    assert.deepEqual(await collect(new DataEngine().use(plugin), split(ciphertext), true), plaintext);
  });

  test(`${algorithm} works through binary, fragmented streams, and file operations`, { skip: !supports(algorithm) }, async () => {
    const { publicKey, privateKey } = await keys(algorithm);
    const sender = new DataEngine().use(new PostQuantumEncryptionPlugin({ algorithm, publicKey, frameSizeBytes: 64 }));
    const recipient = await DataEngine.fromConfig({
      plugins: [{ name: 'post-quantum-encryption', options: { algorithm, privateKey } }],
    });
    const plaintext = randomBytes(513);

    const result = await sender.binary.run(plaintext);
    assert.deepEqual(await recipient.binary.undo(result, { expectedType: 'buffer' }), plaintext);
    assert.deepEqual(await collect(recipient, split(result.data), true), plaintext);
    assert.deepEqual(await collect(recipient, split(await collect(sender, [plaintext])), true), plaintext);
    assert.deepEqual(await collect(recipient, split(await collect(sender, [])), true), Buffer.alloc(0));
    assert.deepEqual(await recipient.binary.undo(
      { ...result, data: await collect(sender, [plaintext]) }, { expectedType: 'buffer' },
    ), plaintext);

    const directory = await mkdtemp(join(tmpdir(), 'pipex-post-quantum-'));
    try {
      const source = join(directory, 'source');
      const encrypted = join(directory, 'encrypted');
      const restored = join(directory, 'restored');
      await writeFile(source, plaintext);
      await sender.file.process(source, encrypted, directory);
      await recipient.file.reverse(encrypted, restored, directory);
      assert.deepEqual(await readFile(restored), plaintext);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  test(`${algorithm} rejects wrong keys, altered data, and truncation`, { skip: !supports(algorithm) }, async () => {
    const { publicKey, privateKey } = await keys(algorithm);
    const plugin = new PostQuantumEncryptionPlugin({ algorithm, publicKey, privateKey });
    const wrongKey = new PostQuantumEncryptionPlugin({ algorithm, privateKey: (await keys(algorithm)).privateKey });
    const packet = await plugin.process(Buffer.from('test data'), context);
    const otherPacket = await plugin.process(Buffer.from('test data'), context);
    assert.notDeepEqual(packet, otherPacket);
    assert.equal(packet.subarray(0, 4).toString(), 'PXKQ');
    await assert.rejects(wrongKey.reverse(packet, context), { code: 'ENCRYPTION_AUTHENTICATION_FAILED' });
    for (const index of [0, 4, 5, 6, packet.length - 1]) {
      const changed = Buffer.from(packet);
      changed[index] ^= 1;
      await assert.rejects(plugin.reverse(changed, context));
    }
    const recipient = new DataEngine().use(plugin);
    await assert.rejects(collect(recipient, split(packet.subarray(0, 100)), true));
    await assert.rejects(collect(recipient, split(packet.subarray(0, -1)), true));
  });

  test(`${algorithm} cancels while waiting for the rest of the header`, { skip: !supports(algorithm), timeout: 2000 }, async () => {
    const { publicKey, privateKey } = await keys(algorithm);
    const plugin = new PostQuantumEncryptionPlugin({ algorithm, publicKey, privateKey });
    const packet = await plugin.process(Buffer.from('cancel'), context);
    const controller = new AbortController();
    const stream = plugin.createStream('decompress', {
      ...context, signal: controller.signal, limits: new DataEngine().limits,
    });
    const completion = finished(stream, { cleanup: true });
    stream.resume();
    stream.write(packet.subarray(0, 100));
    await new Promise(resolve => setImmediate(resolve));
    controller.abort();
    await assert.rejects(completion, { name: 'AbortError' });
  });

  test(`${algorithm} closes the input after a streaming frame failure`, { skip: !supports(algorithm), timeout: 2000 }, async () => {
    const { publicKey } = await keys(algorithm);
    const plugin = new PostQuantumEncryptionPlugin({ algorithm, publicKey });
    const stream = plugin.createStream('compress', {
      ...context, signal: new AbortController().signal, limits: new DataEngine({ maxOutputBytes: 1000 }).limits,
    });
    const completion = finished(stream, { cleanup: true });
    stream.resume();
    stream.write(Buffer.alloc(256));
    await assert.rejects(completion, /output exceeds/);
  });
}

test('post-quantum policy validates key roles and accounts for envelope bytes', { skip: !suites.every(supports) }, async () => {
  const [algorithm, otherAlgorithm] = suites;
  const { publicKey, privateKey } = await keys(algorithm);
  const wrongSuite = await keys(otherAlgorithm);
  assert.throws(() => new PostQuantumEncryptionPlugin({ algorithm, publicKey: privateKey }), /public key/);
  assert.throws(() => new PostQuantumEncryptionPlugin({ algorithm, privateKey: wrongSuite.privateKey }), /private key/);

  const plugin = new PostQuantumEncryptionPlugin({ algorithm, publicKey, privateKey });
  const packet = await plugin.process(Buffer.from('limits'), context);
  const otherRecipient = new PostQuantumEncryptionPlugin({ algorithm: otherAlgorithm, privateKey: wrongSuite.privateKey });
  await assert.rejects(otherRecipient.reverse(packet, context), { code: 'ENCRYPTION_AUTHENTICATION_FAILED' });
  const tooSmall = new DataEngine({ maxOutputBytes: packet.length - 1 }).use(plugin);
  await assert.rejects(tooSmall.binary.run(Buffer.from('limits')), /output exceeds/);
  await assert.rejects(collect(tooSmall, [Buffer.from('limits')]), /output exceeds/);
  const abort = AbortSignal.abort();
  await assert.rejects(plugin.process(Buffer.from('cancel'), { ...context, signal: abort }));
  assert.throws(() => plugin.createStream('decompress', {
    ...context, signal: abort, limits: new DataEngine().limits,
  }));
  const controller = new AbortController();
  const stream = plugin.createStream('compress', {
    ...context, signal: controller.signal, limits: new DataEngine().limits,
  });
  const destination = new Writable({
    write(_, __, callback) {
      controller.abort();
      callback();
    },
  });
  await assert.rejects(pipeline(Readable.from([Buffer.alloc(64 * 1024)]), stream, destination));
});
