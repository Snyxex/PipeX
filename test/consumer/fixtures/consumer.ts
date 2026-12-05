import {
  DataEngine,
  inspectEncryptionEnvelope,
  Plugins,
  ValidationPlugin,
  type EngineResult,
  type ProcessorPlugin,
} from '@snyxex/pipex';
import { KmsEncryptionPlugin } from '@snyxex/pipex/plugins/kms';
import {
  PostQuantumEncryptionPlugin,
  supportsPostQuantumEncryption,
  type EncryptionEnvelopeInfo,
  type PostQuantumEncryptionAlgorithm,
} from '@snyxex/pipex/encryption';

const engine = new DataEngine();
const validationConstructor: typeof ValidationPlugin = Plugins.Validation;
const kmsConstructor: typeof KmsEncryptionPlugin = KmsEncryptionPlugin;
const postQuantumConstructor: typeof PostQuantumEncryptionPlugin = Plugins.PostQuantumEncryption;
const postQuantumAlgorithm: PostQuantumEncryptionAlgorithm = 'MLKEM768-X25519';
const postQuantumSupported: boolean = supportsPostQuantumEncryption(postQuantumAlgorithm);
const encryptionInfo: EncryptionEnvelopeInfo | undefined = inspectEncryptionEnvelope(Buffer.alloc(0));
const plugins: readonly ProcessorPlugin[] = engine.plugins;
const result: EngineResult = await engine.binary.run({ id: 1 });
await engine.binary.undo(result);
void validationConstructor;
void kmsConstructor;
void postQuantumConstructor;
void postQuantumSupported;
void encryptionInfo;
void plugins;
