import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
Object.assign(globalThis, { React });
mock.module('@tauri-apps/api/core', () => ({ invoke: async (name: string) => {
  if (name === 'whisper_get_available_models') return [{ name: 'large-v3-turbo-q5_0', status: 'Available', size_mb: 574 }];
  if (name === 'cohere_get_available_models') return [{ name: 'cohere-nano-Q8_0', status: 'Available', size_mb: 528 }];
  return [];
} }));
const { useTranscriptionModels } = await import('../src/hooks/useTranscriptionModels');
let state: ReturnType<typeof useTranscriptionModels>;
let root: ReactTestRenderer;
function Harness() { state = useTranscriptionModels({ provider: 'cohere', model: 'cohere-nano-Q8_0' }); return <div />; }
afterEach(async () => { await act(async () => root?.unmount()); });
test('discovery selects exact Cohere quant and retains explicit user overrides', async () => {
  await act(async () => { root = create(<Harness />); });
  await act(async () => { await state.fetchModels(); });
  expect(state.selectedModelKey).toBe('cohere:cohere-nano-Q8_0');
  await act(async () => state.setSelectedModelKey('whisper:large-v3-turbo-q5_0'));
  await act(async () => { await state.fetchModels(); });
  expect(state.selectedModelKey).toBe('whisper:large-v3-turbo-q5_0');
});
test('missing Cohere quant requires selection even when another Cohere and Whisper are installed', async () => {
  await act(async () => { root = create(<Harness />); });
  await act(async () => { await state.fetchModels({ provider: 'cohere', model: 'cohere-full-Q5_K_M' }); });
  expect(state.availableModels).toHaveLength(2);
  expect(state.selectedModelKey).toBe('');
  expect(state.loadingModels).toBe(false);
});
