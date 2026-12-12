import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Readable, Writable } from 'node:stream';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DataEngine, OperationAbortedError, UnsupportedReverseError } from '@snyxex/pipex';

const require = createRequire(import.meta.url);
const pkg = require('../../package.json');
const surface = require('../fixtures/public-surface.json');
const vector = require('../fixtures/buffer-contract.json');
const input = Buffer.from(vector.inputHex, 'hex');

test('built package exposes the reference names through every import and require path', async () => {
  assert.deepEqual(Object.keys(pkg.exports).sort(), Object.keys(surface).sort());
  for (const [path, expected] of Object.entries(surface)) {
    const specifier = pkg.name + path.slice(1);
    assert.deepEqual(Object.keys(await import(specifier)).sort(), expected, specifier);
    assert.deepEqual(Object.keys(require(specifier)).sort(), expected, specifier);
  }
});

test('CLI help succeeds on stdout and invalid invocation reports usage on stderr', () => {
  const cli = fileURLToPath(new URL('../../' + pkg.bin.pipex, import.meta.url));
  const invoke = arg => spawnSync(process.execPath, [cli, arg], { encoding: 'utf8', timeout: 5000 });
  const help = invoke('--help');
  assert.equal(help.status, 0);
  assert.equal(help.stderr, '');
  assert.deepEqual(help.stdout.trimEnd().split('\n'), [
    'pipex verify --config ./pipex.mjs --root ./data INPUT',
    'pipex reencrypt --config ./pipex.mjs --root ./data INPUT OUTPUT',
    'pipex migrate --config ./pipex.mjs --root ./data [--dry-run]',
  ]);
  const invalid = invoke('unknown');
  assert.equal(invalid.status, 1);
  assert.equal(invalid.stdout, '');
  assert.equal(invalid.stderr, help.stdout);
});

function observe(engine) {
  const trace = [];
  engine.on('start', () => trace.push('start'));
  engine.on('plugin:after', name => trace.push(name));
  engine.on('end', () => trace.push('end'));
  engine.on('error', error => trace.push(error.name));
  return trace;
}

test('binary FIFO and reverse bytes, metadata and event order', async () => {
  const engine = new DataEngine();
  for (const name of ['A', 'B']) {
    engine.use({ name, version: '1', process: bytes => Buffer.concat([bytes, Buffer.from(name)]),
      reverse(bytes) {
        assert.equal(bytes.at(-1), name.charCodeAt(0));
        return bytes.subarray(0, -1);
      } });
  }
  const trace = observe(engine);
  const result = await engine.binary.run(input);
  assert.deepEqual(result.pipeline, ['A@1', 'B@1']);
  assert.equal(result.originalType, 'buffer');
  assert.equal(result.data.toString('hex'), vector.forwardHex);
  assert.deepEqual(await engine.binary.undo(result), input);
  assert.deepEqual(trace, ['start', 'A', 'B', 'end', 'start', 'B', 'A', 'end']);
});

test('pre-abort and unsupported reverse reject before start, output limit stops the chain', async () => {
  const engine = new DataEngine({maxInputBytes: 2, maxOutputBytes: 1});
  engine.use({name:'identity', version:'1', process: bytes => bytes});
  engine.use({name:'unreachable', version:'1', process: () => assert.fail('late stage ran')});
  const trace = observe(engine);
  await assert.rejects(engine.binary.run(input, {signal: AbortSignal.abort()}), error =>
    error instanceof OperationAbortedError && error.code === 'OPERATION_ABORTED');
  await assert.rejects(engine.binary.undo(input, 'buffer'), error =>
    error instanceof UnsupportedReverseError && error.code === 'UNSUPPORTED_REVERSE');
  assert.deepEqual(trace, []);
  await assert.rejects(engine.binary.run(input), /Plugin output exceeds configured limit/);
  assert.deepEqual(trace, ['start', 'Error']);
});

test('binary format vector and raw stream/file identity preserve bytes', async () => {
  const engine = new DataEngine();
  const packed = Buffer.from(vector.packedHex, 'hex');
  assert.deepEqual(engine.binary.pack(vector.value), packed);
  assert.deepEqual(engine.binary.unpack(packed), vector.value);
  for (const reverse of [false, true]) {
    const chunks = [];
    await engine.stream.pipe(Readable.from([packed.subarray(0, 1), packed.subarray(1)]),
      new Writable({write(chunk, _encoding, done) { chunks.push(chunk); done(); }}), reverse);
    assert.equal(Buffer.concat(chunks).toString('hex'), vector.packedHex);
  }
  const root = await mkdtemp(join(tmpdir(), 'pipex-contract-'));
  try {
    const [source, forward, restored] = ['source', 'forward', 'restored'].map(name => join(root, name));
    await writeFile(source, packed);
    await engine.file.process(source, forward, root);
    await engine.file.reverse(forward, restored, root);
    for (const file of [source, forward, restored]) assert.equal(await readFile(file, 'hex'), vector.packedHex);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

for (const [outcome, finish] of [
  ['throw', () => { throw new Error('stage failed'); }],
  ['oversized output', () => Buffer.alloc(2)],
]) {
  test('synchronous abort takes precedence over ' + outcome, async () => {
    const calls = [];
    const controller = new AbortController();
    const engine = new DataEngine({ maxOutputBytes: 1 });
    engine.use({
      name: 'cancel', version: '1',
      process() {
        calls.push('cancel');
        controller.abort();
        return finish();
      },
    });
    engine.use({
      name: 'later', version: '1',
      process(bytes) { calls.push('later'); return bytes; },
    });
    await assert.rejects(engine.binary.run(Buffer.alloc(1), { signal: controller.signal }),
      error => error instanceof OperationAbortedError && error.code === 'OPERATION_ABORTED');
    assert.deepEqual(calls, ['cancel']);
  });
}
