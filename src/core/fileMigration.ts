import { lstatSync, realpathSync, statSync } from 'node:fs';
import path from 'node:path';
import { assertExists, resolveOutputPath } from './core.js';
import type { DataEngine } from './dataEngine.js';
import { throwIfAborted } from './operations.js';
import type { FileOperationOptions } from './types.js';
import { EncryptionPlugin } from '../plugin/encryption.js';
import { PostQuantumEncryptionPlugin } from '../plugin/postQuantumEncryption.js';

export interface FileMigrationEntry {
  readonly input: string;
  readonly output: string;
}

export interface FileMigrationResult extends FileMigrationEntry {
  readonly status: 'ready' | 'migrated' | 'failed';
  readonly error?: string;
}

export interface FileMigrationOptions extends FileOperationOptions {
  readonly dryRun?: boolean;
}

/** Processes independently committed files in order. Pass pending entries to resume a batch. */
export async function migrateFiles(
  source: DataEngine,
  destination: DataEngine,
  entries: readonly FileMigrationEntry[],
  allowedRoot: string,
  options: FileMigrationOptions = {},
): Promise<FileMigrationResult[]> {
  const { signal, dryRun } = options;
  throwIfAborted(signal);
  for (const [engine, reverse] of [[source, true], [destination, false]] as const) {
    if (!engine.plugins.some(plugin => plugin instanceof EncryptionPlugin || plugin instanceof PostQuantumEncryptionPlugin)) {
      throw new Error('[PipeX] Migration requires file encryption in both pipelines');
    }
    const { issues } = engine.preflight({ target: 'file', reverse, requireNativeStreaming: true });
    if (issues.length) throw new Error(`[PipeX] Migration preflight failed: ${issues[0]?.code}`);
  }
  const root = realpathSync.native(path.resolve(allowedRoot));
  const prepared = entries.map(({ input, output }) => {
    try { return { input: assertExists(input, root), output: resolveOutputPath(output, root) }; }
    catch (error) { return { input, output, error: (error as Error).message }; }
  });
  const pathKey = (name: string) => process.platform === 'win32' ? name.toLowerCase() : name;
  const inputs = new Set(prepared.filter(entry => !entry.error).map(entry => pathKey(entry.input)));
  const outputs = new Map<string, number>();
  for (const entry of prepared) {
    if (!entry.error) {
      const key = pathKey(entry.output);
      outputs.set(key, (outputs.get(key) ?? 0) + 1);
    }
  }
  const results: FileMigrationResult[] = [];
  for (const entry of prepared) {
    const { input, output } = entry;
    const key = pathKey(output);
    try {
      if (entry.error) throw new Error(entry.error);
      if (inputs.has(key) || outputs.get(key) !== 1) throw new Error('[PipeX] Overlapping migration paths');
      throwIfAborted(signal);
      if (dryRun) {
        const target = lstatSync(output, { bigint: true, throwIfNoEntry: false });
        if (target) {
          if (!target.isFile()) throw new Error('[PipeX] Invalid migration destination');
          const original = statSync(input, { bigint: true });
          if (original.dev === target.dev && original.ino === target.ino) throw new Error('[PipeX] Overlapping migration paths');
        }
        await source.file.verify(input, root, options);
      } else {
        await source.file.reencrypt(input, output, destination, root, options);
      }
      results.push({ input, output, status: dryRun ? 'ready' : 'migrated' });
    } catch (error) {
      results.push({ input, output, status: 'failed', error: error instanceof Error ? error.message : String(error) });
    }
  }
  return results;
}
