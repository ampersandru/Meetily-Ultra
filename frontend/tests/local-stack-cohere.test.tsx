import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
Object.assign(globalThis, { React });
let status: any = {
  recording: false,
  liveConfig: { provider: 'cohere', model: 'cohere-transcribe-2.0-nano-Q8_0' },
  postCallConfig: { provider: 'cohere', model: 'cohere-transcribe-2.0-Q8_0' },
  cohere: { loaded: true, model: 'cohere-transcribe-2.0-nano-Q8_0', backend: 'CUDA0', lastModel: 'cohere-transcribe-2.0-nano-Q8_0', lastBackend: 'CUDA0' },
  parakeet: { loaded: false, model: null, backend: 'CPU' },
  whisper: { loaded: false, model: null }, sttBackend: 'CUDA',
};
mock.module('@tauri-apps/api/core', () => ({ invoke: async () => status }));
mock.module('sonner', () => ({ toast: { success: mock(), error: mock() } }));
const { LocalStackStatus } = await import('../src/components/LocalStackStatus');
let root: ReactTestRenderer;
afterEach(async () => { await act(async () => root?.unmount()); });
test('configured Cohere roles report the exact loaded model and observed backend', async () => {
  await act(async () => { root = create(<LocalStackStatus />); });
  const text = JSON.stringify(root.toJSON());
  expect(text).toContain('Cohere Transcribe 2');
  expect(text).toContain('cohere-transcribe-2.0-Q8_0');
  expect(text).toContain('NVIDIA CUDA (CUDA0) active');
  expect(text).not.toContain('Parakeet preferred');
  const badges = root.root.findAllByType('span').map(s => s.props.children);
  expect(badges.filter(s => s === 'Loaded')).toHaveLength(1);
  expect(badges.filter(s => s === 'Unloaded')).toHaveLength(1);
});
test('CUDA app compilation does not imply Cohere has observed a CUDA backend', async () => {
  status = { ...status, cohere: { loaded: true, model: status.liveConfig.model, backend: null } };
  await act(async () => { root = create(<LocalStackStatus />); });
  const text = JSON.stringify(root.toJSON());
  expect(text).toContain('Backend pending first inference');
  expect(text).toContain('backend not observed');
});

test('Cohere acceleration retains observed backend after idle unload', async () => {
  status = { ...status, cohere: { loaded: false, model: null, backend: null, lastModel: status.postCallConfig.model, lastBackend: 'CUDA0' } };
  await act(async () => { root = create(<LocalStackStatus />); });
  expect(JSON.stringify(root.toJSON())).toContain('NVIDIA CUDA (CUDA0) · last used');
});
