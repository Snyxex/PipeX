---
name: migration-compatibility
description: Migrate PipeX versions and encrypted formats safely.
---
# migration compatibility

Use this skill when the task matches the description.

## Instructions
Read package.json, docs/security/encryption-migration.md, README and changelog if present. Check actual exports and behavior for installed version, Node >=22 declaration, and ESM requirements. For binary.undo reconstructed data, use trusted expectedType. Encryption v4 writer produces versioned PXAE; plan and test legacy-reader disablement. Preserve dlq/setDlq compatibility. Do not claim backward compatibility without fixtures and tests.

## PipeX 1.1 usage

Use `resolveEncryptionPlugin(record.keyVersion, resolver, signal)` to select a configured classic, PQ, or KMS plugin using a key version from trusted application metadata. Keep historic keys available until their records are migrated. An unknown version fails without trying alternative keys. Existing wire formats carry no new key version field.

Use `migrateFiles(source, destination, entries, allowedRoot, { dryRun: true })` with `{ input, output }` entries. The dry run checks pipeline capabilities and target paths and authenticates inputs. Each actual migration commits separately. Retain the report and resubmit pending entries to resume. Keep classic writers configured for older peers and enable each PQ suite for peers provisioned for it. See the [migration guide](../../docs/security/encryption-migration.md).

During migration, use the original reader with its classic or historical settings. Apply `requirePostQuantum: true` to the destination engine with the built-in PQ encryption plugin last. Enable the policy on reader endpoints after their data and keys have migrated.

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
