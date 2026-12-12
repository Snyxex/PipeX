import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CompressionPlugin, DataEngine } from '@snyxex/pipex';

const member = Buffer.from('1f8b08000000000000034b040043beb7e801000000', 'hex');
const empty = Buffer.from('1f8b08000000000002ff03000000000000000000', 'hex');
// Stored DEFLATE block containing A, NUL, B.
const binary = Buffer.from('1f8b0800000000000003010300fcff410042591ecb1603000000', 'hex');
const nul = Buffer.of(0);
const corrupt = Buffer.from(member);
corrupt[corrupt.length - 8] ^= 1;

function reverse(parts, maxOutputBytes = 128, inputBudget) {
  const packet = Buffer.concat([Buffer.of(1), ...parts]);
  const limits = { ...new DataEngine().limits, maxInputBytes: inputBudget ?? packet.length, maxOutputBytes };
  return new CompressionPlugin({ type: 'gzip' }).reverse(packet, { requestId: 'member-test', metadata: {}, limits });
}

test('gzip stops at NUL only after a validated member', async () => {
  for (const suffix of [Buffer.alloc(0), nul, Buffer.of(0, 1), Buffer.concat([nul, member])]) {
    assert.deepEqual(await reverse([member, suffix]), Buffer.from('a'));
  }
  assert.deepEqual(await reverse([empty, nul, member]), Buffer.alloc(0));
  assert.deepEqual(await reverse([binary]), Buffer.of(65, 0, 66));
  for (const parts of [[], [nul], [nul, member], [corrupt, nul], [member, Buffer.of(1)],
    [member, member.subarray(0, -1)], [member, corrupt], [member.subarray(0, -1)]]) {
    await assert.rejects(reverse(parts));
  }
});

test('gzip applies one budget across concatenated members and charges the entire packet', async () => {
  const parts = [member, empty, member];
  const packetSize = 1 + parts.reduce((size, part) => size + part.length, 0);
  assert.deepEqual(await reverse(parts, 2, packetSize), Buffer.from('aa'));
  await assert.rejects(reverse(parts, 1, packetSize));
  await assert.rejects(reverse(parts, 2, packetSize - 1));
});

test('gzip reads terminated optional names across the 65535-byte boundary', async () => {
  const header = Buffer.from(member.subarray(0, 10));
  header[3] = 8; // FNAME
  for (const length of [65535, 65536]) {
    assert.deepEqual(await reverse([header, Buffer.alloc(length, 65), nul, member.subarray(10)]), Buffer.from('a'));
  }
});

test('gzip validates the header checksum across a long name and comment', async () => {
  const header = Buffer.from(member.subarray(0, 10));
  header[3] = 26; // FHCRC | FNAME | FCOMMENT
  const field = Buffer.alloc(65536, 65);
  const prefix = [header, field, nul, field, nul];
  const body = member.subarray(10);
  assert.deepEqual(await reverse([...prefix, Buffer.of(25, 201), body]), Buffer.from('a'));
  await assert.rejects(reverse([...prefix, Buffer.of(24, 201), body]));
  await assert.rejects(reverse([header, field, nul, field]));
});
