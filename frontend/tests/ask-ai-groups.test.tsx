import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
const calls: any[] = [];
mock.module('@tauri-apps/api/core', () => ({
  invoke: async (command: string, args: any) => {
    calls.push([command, args]);
    return { answer: 'Answer', sources: [] };
  },
}));
mock.module('@/contexts/WorkspaceContext', () => ({
  useWorkspace: () => ({
    groups: [
      { id: 'a', name: 'Alpha' },
      { id: 'b', name: 'Beta' },
    ],
    groupsLoaded: true,
  }),
}));
mock.module('@/components/chat/ChatThread', () => ({
  ChatThread: (props: any) => <div data-chat {...props} />,
}));
mock.module('@/components/ui/button', () => ({
  Button: ({ children, ...props }: any) => (
    <button {...props}>{children}</button>
  ),
}));
const { default: AskAiPage } = await import('../src/app/ask-ai/page');
let root: ReactTestRenderer;
afterEach(async () => {
  await act(async () => root?.unmount());
  calls.length = 0;
});
test('all groups and Ungrouped default on; deselection reaches native retrieval', async () => {
  await act(async () => {
    root = create(<AskAiPage />);
  });
  expect(root.root.findAllByType('input').map((n) => n.props.checked)).toEqual([
    true,
    true,
    true,
  ]);
  const chat = () => root.root.findByProps({ 'data-chat': true });
  await act(async () => chat().props.ask('Deadlines?', []));
  expect(calls.at(-1)).toEqual([
    'api_ask_workspace',
    {
      question: 'Deadlines?',
      groupIds: ['a', 'b'],
      includeUngrouped: true,
      history: [],
    },
  ]);
  const originalKey = chat().props.historyKey;
  await act(async () => root.root.findAllByType('input')[0].props.onChange());
  expect(chat().props.historyKey).not.toBe(originalKey);
  await act(async () => chat().props.ask('Next steps?', []));
  expect(calls.at(-1)[1].groupIds).toEqual(['b']);
  expect(calls.at(-1)[1].includeUngrouped).toBe(true);
  await act(async () =>
    root.root
      .findAllByType('input')[2]
      .props.onChange({ target: { checked: false } }),
  );
  await act(async () => chat().props.ask('Next steps?', []));
  expect(calls.at(-1)[1].includeUngrouped).toBe(false);
});
