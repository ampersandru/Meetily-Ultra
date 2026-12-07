import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
import { cohereBusy, cohereLabel } from '../src/lib/cohere';
Object.assign(globalThis, { React });
const calls: Array<[string, any]> = [];
let receive: (event: any) => void;
let runtime = true;
let downloaded = false;
let status: any = null;
const list = () => ['nano', 'full'].flatMap(family => ['Q8_0', 'Q5_K_M'].map(quant => ({
  name: `cohere-${family}-${quant}`, family, quant, size_mb: 528,
  status: downloaded ? 'Available' : 'Missing',
})));
mock.module('@tauri-apps/api/core', () => ({ invoke: async (name: string, args: any) => {
  calls.push([name, args]);
  if (name === 'cohere_get_available_models') return list();
  if (name === 'cohere_runtime_ready') return runtime;
  if (name === 'cohere_download_status') return status;
  if (name === 'cohere_download_model') { downloaded = true; }
} }));
mock.module('@tauri-apps/api/event', () => ({ listen: async (_name: string, fn: any) => { receive = fn; return () => {}; } }));
mock.module('@/components/ui/button', () => ({ Button: (props: any) => <button {...props} /> }));
const { CohereModelManager } = await import('../src/components/CohereModelManager');
let root: ReactTestRenderer;
afterEach(async () => { await act(async () => root?.unmount()); calls.length = 0; runtime = true; downloaded = false; status = null; });

test('download selected quantization without activating either transcription default', async () => {
  const select = mock(async () => true);
  await act(async () => { root = create(<CohereModelManager mode="live" onSelect={select} />); });
  await act(async () => root.root.findByProps({ 'aria-label': 'nano quantization for live' }).props.onChange({ target: { value: 'Q5_K_M' } }));
  await act(async () => root.root.findAllByType('button')[0].props.onClick());
  expect(calls).toContainEqual(['cohere_download_model', { name: 'cohere-nano-Q5_K_M' }]);
  expect(select).not.toHaveBeenCalled();
  await act(async () => root.root.findByProps({ 'aria-label': 'Use Cohere Nano · Q5_K_M for live' }).props.onClick());
  expect(select).toHaveBeenCalledWith('cohere-nano-Q5_K_M');
});
test('post-call chooses full independently and missing runtime prevents selection', async () => {
  downloaded = true; const select = mock(async () => true);
  await act(async () => { root = create(<CohereModelManager mode="post-call" onSelect={select} />); });
  await act(async () => root.root.findByProps({ 'aria-label': 'Use Cohere Transcribe 2 · Q8_0 for post-call' }).props.onClick());
  expect(select).toHaveBeenCalledWith('cohere-full-Q8_0');
  await act(async () => root.unmount()); runtime = false;
  await act(async () => { root = create(<CohereModelManager mode="post-call" onSelect={select} />); });
  expect(root.root.findAllByType('button').every(b => b.props.disabled)).toBe(true);
  expect(root.root.findByProps({ role: 'alert' })).toBeDefined();
});
test('native transfer snapshot survives navigation and completion refreshes model choices', async () => {
  status = { model: 'cohere-nano-Q8_0', percent: 80, phase: 'downloading' };
  await act(async () => { root = create(<CohereModelManager mode="live" onSelect={async () => true} />); });
  expect(root.root.findByProps({ role: 'status' })).toBeDefined();
  expect(root.root.findAllByType('button').every(b => b.props.disabled)).toBe(true);
  downloaded = true;
  await act(async () => receive({ payload: { ...status, percent: 100, phase: 'ready' } }));
  expect(root.root.findByProps({ 'aria-label': 'Use Cohere Nano · Q8_0 for live' })).toBeDefined();
  expect(cohereBusy({ ...status, phase: 'verifying' })).toBe(true);
  expect(cohereBusy({ ...status, phase: 'error' })).toBe(false);
  expect(cohereLabel({ family: 'full', quant: 'Q8_0' })).toBe('Cohere Transcribe 2 · Q8_0');
});
