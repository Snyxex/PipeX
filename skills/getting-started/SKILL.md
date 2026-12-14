---
name: getting-started
description: Install PipeX and build a first ESM or TypeScript integration.
---
# getting started

Use this skill when the task matches the description.

## Instructions
Use Node >=22 and ESM. Check README and package.json: the scoped package is `@snyxex/pipex`; verify registry availability for the intended version. Import DataEngine and plugins from '@snyxex/pipex'. Create an engine, configure plugins before running operations, and verify binary.run/undo on trusted inputs. Never invent default configuration; verify ESM and CommonJS exports. Confirm the installed version's exports.

## Verification
Inspect the checked-out source and relevant tests before proposing code. Prefer the public API, document assumptions, and do not claim tests passed unless executed.
