import {
  DataEngine,
  Plugins,
  ValidationPlugin,
  type EngineResult,
  type ProcessorPlugin,
} from '@snyxex/pipex';
import { KmsEncryptionPlugin } from '@snyxex/pipex/plugins/kms';
import { PostQuantumEncryptionPlugin, type PostQuantumEncryptionAlgorithm } from '@snyxex/pipex/encryption';

const engine = new DataEngine();
const validationConstructor: typeof ValidationPlugin = Plugins.Validation;
const kmsConstructor: typeof KmsEncryptionPlugin = KmsEncryptionPlugin;
const postQuantumConstructor: typeof PostQuantumEncryptionPlugin = Plugins.PostQuantumEncryption;
const postQuantumAlgorithm: PostQuantumEncryptionAlgorithm = 'MLKEM768-X25519';
const plugins: readonly ProcessorPlugin[] = engine.plugins;
const result: EngineResult = await engine.binary.run({ id: 1 });
await engine.binary.undo(result);
void validationConstructor;
void kmsConstructor;
void postQuantumConstructor;
void postQuantumAlgorithm;
void plugins;
