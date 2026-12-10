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

test('engine card selects Cohere and hides model options until active', async () => {
  const select = mock(async () => true);
  await act(async () => { root = create(<CohereModelManager mode="live" onSelect={select} />); });
  expect(root.root.findAllByType('select')).toHaveLength(0);
  await act(async () => root.root.findByProps({ 'aria-label': 'Cohere Transcribe 2 for live' }).props.onClick());
  expect(select).toHaveBeenCalledWith('cohere-nano-Q8_0');
  await act(async () => root.update(<CohereModelManager mode="live" active selectedModel="cohere-nano-Q8_0" onSelect={select} />));
  expect(root.root.findByProps({ 'aria-pressed': true })).toBeDefined();
  await act(async () => root.root.findByProps({ 'aria-label': 'nano quantization for live' }).props.onChange({ target: { value: 'Q5_K_M' } }));
  expect(select).toHaveBeenLastCalledWith('cohere-nano-Q5_K_M');
  expect(root.root.findAllByType('button').some(b => String(b.props.children).includes('Use for'))).toBe(false);
});

test('download manager downloads quantization without changing defaults', async () => {
  const select = mock(async () => true);
  await act(async () => { root = create(<CohereModelManager mode="downloads" onSelect={select} />); });
  await act(async () => root.root.findByProps({ 'aria-label': 'nano quantization for downloads' }).props.onChange({ target: { value: 'Q5_K_M' } }));
  await act(async () => root.root.findAllByType('button')[0].props.onClick());
  expect(calls).toContainEqual(['cohere_download_model', { name: 'cohere-nano-Q5_K_M' }]);
  expect(select).not.toHaveBeenCalled();
});

test('post-call family selects exact model independently and missing runtime prevents activation', async () => {
  downloaded = true; const select = mock(async () => true);
  await act(async () => { root = create(<CohereModelManager active mode="post-call" onSelect={select} />); });
  await act(async () => root.root.findByProps({ 'aria-label': 'full model for post-call' }).props.onChange());
  expect(select).toHaveBeenCalledWith('cohere-full-Q8_0');
  await act(async () => root.unmount()); runtime = false; select.mockClear();
  await act(async () => { root = create(<CohereModelManager active mode="post-call" onSelect={select} />); });
  await act(async () => root.root.findByProps({ 'aria-label': 'Cohere Transcribe 2 for post-call' }).props.onClick());
  expect(select).not.toHaveBeenCalled();
  expect(root.root.findByProps({ role: 'alert' })).toBeDefined();
});

test('native transfer snapshot survives navigation and completion refreshes choices', async () => {
  status = { model: 'cohere-nano-Q8_0', percent: 80, phase: 'downloading' };
  await act(async () => { root = create(<CohereModelManager mode="downloads" activeOnly />); });
  expect(root.root.findByProps({ role: 'status' })).toBeDefined();
  expect(root.root.findAllByType('button').every(b => b.props.disabled)).toBe(true);
  downloaded = true;
  await act(async () => receive({ payload: { ...status, percent: 100, phase: 'ready' } }));
  expect(root.toJSON()).toBe(null);
  expect(cohereBusy({ ...status, phase: 'verifying' })).toBe(true);
  expect(cohereBusy({ ...status, phase: 'error' })).toBe(false);
  expect(cohereLabel({ family: 'full', quant: 'Q8_0' })).toBe('Cohere Transcribe 2 · Q8_0');
});
