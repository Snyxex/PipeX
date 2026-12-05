#!/usr/bin/env node
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { DataEngine, migrateFiles, type FileMigrationEntry } from '../index.js';

const usage = [
  'pipex verify --config ./pipex.mjs --root ./data INPUT',
  'pipex reencrypt --config ./pipex.mjs --root ./data INPUT OUTPUT',
  'pipex migrate --config ./pipex.mjs --root ./data [--dry-run]',
].join('\n');

async function main() {
  const { values, positionals: [command, ...paths] } = parseArgs({
    allowPositionals: true,
    options: { config: { type: 'string' }, root: { type: 'string' }, 'dry-run': { type: 'boolean' }, help: { type: 'boolean' } },
  });
  if (values.help) {
    console.log(usage);
    return;
  }
  const arity = new Map([['verify', 1], ['reencrypt', 2], ['migrate', 0]]);
  if (!command || paths.length !== arity.get(command) || !values.config || !values.root || (values['dry-run'] && command !== 'migrate')) {
    throw new Error(usage);
  }
  // The explicitly selected module is executable, trusted operator configuration.
  const config = await import(pathToFileURL(resolve(values.config)).href) as {
    source?: DataEngine;
    destination?: DataEngine;
    entries?: FileMigrationEntry[];
  };
  if (!(config.source instanceof DataEngine)) throw new Error('Configuration must export a source DataEngine');
  if (command === 'verify') {
    await config.source.file.verify(paths[0]!, values.root);
    console.log(JSON.stringify({ status: 'verified', input: paths[0] }));
    return;
  }
  if (!(config.destination instanceof DataEngine)) throw new Error('Configuration must export a destination DataEngine');
  const entries = command === 'reencrypt' ? [{ input: paths[0]!, output: paths[1]! }] : config.entries;
  if (!Array.isArray(entries)) throw new Error('Configuration must export an entries array');
  const results = await migrateFiles(config.source, config.destination, entries, values.root, { dryRun: values['dry-run'] });
  console.log(JSON.stringify(results));
  if (results.some(result => result.status === 'failed')) process.exitCode = 1;
}

void main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
});
