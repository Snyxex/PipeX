---
name: file-processing
description: Process files securely using PipeX file controller.
---
# file processing

Use this skill when the task matches the description.

## Instructions
Use engine.file.process(inputPath, outputPath, allowedRoot, { timeoutMs }) and file.reverse for inverse transformation. Parent directories must exist. allowedRoot defaults to current working directory; prefer explicit exclusive-control roots. PipeX rejects traversal, symlink escapes, special files and same/hard-linked input-output. Native bindings use Koffi; test actual target OS and atomic replacement failure cases. Never bypass file controller path validation.

## PipeX 1.1 usage

Check pipeline capabilities with `engine.preflight({ target: 'file', reverse: true, requireNativeStreaming: true })`. Use `engine.file.verify(input, allowedRoot, { signal })` for full authentication through a native reverse pipeline with built-in classic or post-quantum encryption. Verification discards plaintext. Use `sourceEngine.file.reencrypt(input, output, destinationEngine, allowedRoot, { signal })` for atomic migration between native streaming pipelines. Use distinct paths under the allowed root.

The `pipex` CLI accepts a trusted executable ESM configuration using `--config` and a directory using `--root`. Use `verify INPUT`, `reencrypt INPUT OUTPUT`, or `migrate --dry-run`. See the [README](../../README.md#files) for setup.

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
