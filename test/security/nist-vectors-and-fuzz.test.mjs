import assert from 'node:assert/strict';
import { createCipheriv, createDecipheriv, createHmac, hkdfSync } from 'node:crypto';
import { test } from 'node:test';
import { DataEngine, EncryptionPlugin, HashingPlugin } from '../../dist/index.mjs';

test('NIST SP 800-38D Test Case 16 (AES-256-GCM with AAD) matches node:crypto primitive', async () => {
  const key = Buffer.from('feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308', 'hex');
  const iv = Buffer.from('cafebabefacedbaddecaf888', 'hex');
  const plaintext = Buffer.from(
    'd9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72' +
    '1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39',
    'hex'
  );
  const aad = Buffer.from('feedfacedeadbeeffeedfacedeadbeefabaddad2', 'hex');
  const expectedCiphertext = Buffer.from(
    '522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa' +
    '8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662',
    'hex'
  );
  const expectedTag = Buffer.from('76fc6ece0f4e1768cddf8853bb2d551b', 'hex');

  const cipher = createCipheriv('aes-256-gcm', key, iv);
  cipher.setAAD(aad);
  const encrypted = Buffer.concat([cipher.update(plaintext), cipher.final()]);
  const tag = cipher.getAuthTag();
  assert.deepEqual(encrypted, expectedCiphertext);
  assert.deepEqual(tag, expectedTag);

  const decipher = createDecipheriv('aes-256-gcm', key, iv);
  decipher.setAAD(aad);
  decipher.setAuthTag(tag);
  const decrypted = Buffer.concat([decipher.update(encrypted), decipher.final()]);
  assert.deepEqual(decrypted, plaintext);
});

test('RFC 4231 / FIPS 198-1 HMAC-SHA-256 test vectors match HashingPlugin and node:crypto', async () => {
  // RFC 4231 Test Case 1: 20-byte key 0x0b * 20 (ASCII 0x0b is 20 chars >= 16)
  const key1 = '\x0b'.repeat(20);
  const data1 = Buffer.from('Hi There', 'utf8');
  const expected1 = Buffer.from('b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7', 'hex');

  const engine = new DataEngine().use(new HashingPlugin({ algorithm: 'sha256', secret: key1 }));
  const signed = await engine.binary.run(data1);
  assert.deepEqual(signed.data.subarray(data1.length), expected1);
  const verified = await engine.binary.undo(signed.data, 'buffer');
  assert.deepEqual(verified, data1);

  // RFC 4231 Test Case 2: "Jefe"
  const expected2 = Buffer.from('5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843', 'hex');
  assert.deepEqual(createHmac('sha256', Buffer.from('Jefe', 'utf8')).update('what do ya want for nothing?').digest(), expected2);
});

test('RFC 5869 HKDF-SHA-256 Test Case 1 matches node:crypto hkdfSync', () => {
  const ikm = Buffer.from('0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b', 'hex');
  const salt = Buffer.from('000102030405060708090a0b0c', 'hex');
  const info = Buffer.from('f0f1f2f3f4f5f6f7f8f9', 'hex');
  const expectedOkm = Buffer.from(
    '3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865',
    'hex'
  );
  const derived = Buffer.from(hkdfSync('sha256', ikm, salt, info, 42));
  assert.deepEqual(derived, expectedOkm);
});

test('PXAE framed reader rejects every single-byte truncation and deterministic bit-flip', async () => {
  const key = Buffer.alloc(32, 0x42);
  const engine = new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key }));
  const payload = Buffer.from('NIST framing integrity and truncation fuzz test payload');
  const { data: packet } = await engine.binary.run(payload);

  // Every truncated prefix must fail closed
  for (let len = 0; len < packet.length; len += 1) {
    await assert.rejects(
      () => engine.binary.undo(packet.subarray(0, len), 'buffer')
    );
  }

  // Flipping each byte across the packet must fail closed
  for (let i = 0; i < packet.length; i += 1) {
    const mutated = Buffer.from(packet);
    mutated[i] ^= 0x01;
    await assert.rejects(
      () => engine.binary.undo(mutated, 'buffer')
    );
  }
});

test('Cross-algorithm and associatedData downgrade attempts fail closed', async () => {
  const key = Buffer.alloc(32, 0x7a);
  const aad = Buffer.from('tenant:alpha|env:prod');
  const aesWriter = new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key, associatedData: aad }));
  const chachaReader = new DataEngine().use(new EncryptionPlugin({ algorithm: 'chacha20-poly1305', key, associatedData: aad }));
  const noAadReader = new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key }));
  const wrongAadReader = new DataEngine().use(new EncryptionPlugin({ algorithm: 'aes-256-gcm', key, associatedData: Buffer.from('tenant:beta|env:prod') }));

  const { data: packet } = await aesWriter.binary.run(Buffer.from('sensitive'));
  await assert.rejects(() => chachaReader.binary.undo(packet, 'buffer'));
  await assert.rejects(() => noAadReader.binary.undo(packet, 'buffer'));
  await assert.rejects(() => wrongAadReader.binary.undo(packet, 'buffer'));
});
