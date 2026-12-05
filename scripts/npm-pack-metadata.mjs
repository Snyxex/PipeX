import assert from 'node:assert/strict';

export function readNpmPackMetadata(output, packageName) {
  // npm 12 returns an object keyed by package name. Older versions return an array.
  const start = /^(?:\[\s*\{|\{\s*")/m.exec(output);
  assert.ok(start, 'npm pack did not emit JSON package metadata');
  const metadata = JSON.parse(output.slice(start.index));
  const pack = Array.isArray(metadata)
    ? metadata.find(entry => entry.name === packageName)
    : metadata[packageName];
  assert.ok(
    pack?.name === packageName && typeof pack.filename === 'string' && Array.isArray(pack.files),
    `npm pack metadata is incomplete for ${packageName}`,
  );
  return pack;
}
