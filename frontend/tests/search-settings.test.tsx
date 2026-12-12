import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
let settings: any = {
  provider: 'remote',
  localModelPath: '',
  remoteBaseUrl: 'http://localhost:8080',
  remoteApiKey: '',
  remoteModel: 'embeddinggemma2',
  dimensions: 768,
  maxContext: 2048,
  imageEmbeddingsEnabled: false,
  semanticSearchEnabled: true,
  defaultSearchMode: 'hybrid',
  autoIndexAfterProcessing: false,
};
const calls: Array<[string, any]> = [];
mock.module('@tauri-apps/api/core', () => ({
  invoke: async (command: string, args: any) => {
    calls.push([command, args]);
    if (command === 'get_embedding_settings') return { ...settings };
    if (command === 'save_embedding_settings') {
      settings = { ...args.settings };
      return;
    }
    if (command === 'get_local_embedding_model_status')
      return {
        installed: false,
        path: 'model.gguf',
        sizeBytes: 0,
        filename: 'embeddinggemma-2-Q8_0.gguf',
      };
    if (command === 'get_embedding_index_stats')
      return { indexedMeetings: 1, totalMeetings: 2, totalChunks: 3 };
    if (command === 'backfill_embeddings')
      return {
        indexedMeetings: 1,
        totalChunks: 3,
        skippedMeetings: 1,
        failedMeetings: 0,
      };
  },
}));
mock.module('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));
mock.module('sonner', () => ({
  toast: { success: () => {}, error: () => {} },
}));
mock.module('@/components/ui/button', () => ({
  Button: ({ children, ...props }: any) => (
    <button {...props}>{children}</button>
  ),
}));
mock.module('@/components/ui/switch', () => ({
  Switch: ({ checked, onCheckedChange, ...props }: any) => (
    <button
      role="switch"
      {...props}
      aria-checked={checked}
      onClick={() => onCheckedChange(!checked)}
    />
  ),
}));
const { SearchSettings } = await import('../src/components/SearchSettings');
let root: ReactTestRenderer;
afterEach(async () => {
  await act(async () => root?.unmount());
  calls.length = 0;
});
function label(value: any): string {
  if (value == null || typeof value === 'boolean') return '';
  if (typeof value === 'string') return value;
  if (Array.isArray(value)) return value.map(label).join('');
  return label(value.props?.children);
}
function button(text: string) {
  return root.root
    .findAllByType('button')
    .find((n) => label(n.props.children).includes(text))!;
}
test('one provider panel and download control, with no Disabled choice', async () => {
  await act(async () => {
    root = create(<SearchSettings />);
  });
  expect(
    root.root
      .findAllByType('button')
      .filter((n) =>
        label(n.props.children).includes('Download embeddinggemma2'),
      ),
  ).toHaveLength(0);
  await act(async () => button('Local (CUDA / Metal)').props.onClick());
  expect(button('Download embeddinggemma2')).toBeDefined();
  expect(
    root.root
      .findAllByType('button')
      .filter((n) =>
        label(n.props.children).includes('Download embeddinggemma2'),
      ),
  ).toHaveLength(1);
  expect(
    root.root
      .findAllByType('button')
      .some((n) => n.props.children === 'Disabled'),
  ).toBe(false);
  expect(settings.provider).toBe('local');
});
test('missing and full reindex use different native modes and auto-index is persisted', async () => {
  await act(async () => {
    root = create(<SearchSettings />);
  });
  await act(async () => button('Reindex Missing Meetings').props.onClick());
  expect(calls).toContainEqual(['backfill_embeddings', { force: false }]);
  await act(async () =>
    button('Rescan & Reindex All Meetings & Notes').props.onClick(),
  );
  expect(calls).toContainEqual(['backfill_embeddings', { force: true }]);
  await act(async () =>
    root.root.findByProps({ 'aria-label': 'Automatically index completed meetings' }).props.onCheckedChange(true),
  );
  expect(settings.autoIndexAfterProcessing).toBe(true);
});
