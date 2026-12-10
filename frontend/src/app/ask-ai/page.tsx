'use client';
import { useCallback, useState } from 'react';
import Link from 'next/link';
import { invoke } from '@tauri-apps/api/core';
import { ChatThread } from '@/components/chat/ChatThread';
import { useWorkspace } from '@/contexts/WorkspaceContext';
import { Button } from '@/components/ui/button';
type Source = {
  meetingId: string;
  meetingTitle: string;
  sourceType: string;
  snippet: string;
};
export default function AskAiPage() {
  const { groups, groupsLoaded } = useWorkspace();
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const [ungrouped, setUngrouped] = useState(true);
  const [asking, setAsking] = useState(false);
  const [sources, setSources] = useState<Source[]>([]);
  const included = groups
    .filter((g) => !excluded.has(g.id))
    .map((g) => g.id)
    .sort();
  const scopeKey = JSON.stringify([included, ungrouped]);
  const [sourceScope, setSourceScope] = useState(scopeKey);
  const ask = useCallback(
    async (
      question: string,
      history: Array<{ question: string; answer: string }>,
    ) => {
      setAsking(true);
      try {
        const result = await invoke<{ answer: string; sources: Source[] }>(
          'api_ask_workspace',
          {
            question,
            groupIds: JSON.parse(scopeKey)[0],
            includeUngrouped: ungrouped,
            history,
          },
        );
        setSources(result.sources);
        setSourceScope(scopeKey);
        return result.answer;
      } finally {
        setAsking(false);
      }
    },
    [scopeKey, ungrouped],
  );
  return (
    <main className="flex h-full min-h-0 flex-col gap-4 overflow-auto p-6">
      <header>
        <h1 className="text-xl font-semibold text-af-text">Ask AI</h1>
        <p className="mt-1 text-sm text-af-text-3">
          Ask your configured AI about transcripts, summaries, notes, and action
          items across meetings.
        </p>
      </header>
      <section
        aria-label="Included groups"
        className="rounded-2xl border border-af-border p-4"
      >
        <div className="mb-3 flex flex-wrap items-center gap-2">
          <h2 className="mr-auto text-sm font-medium">Include groups</h2>
          <Button
            size="sm"
            variant="secondary"
            disabled={asking}
            onClick={() => {
              setExcluded(new Set());
              setUngrouped(true);
            }}
          >
            Select all
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={asking}
            onClick={() => {
              setExcluded(new Set(groups.map((g) => g.id)));
              setUngrouped(false);
            }}
          >
            Deselect all
          </Button>
        </div>
        <div className="flex flex-wrap gap-x-5 gap-y-3">
          {groups.map((group) => (
            <label key={group.id} className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                disabled={asking}
                checked={!excluded.has(group.id)}
                onChange={() =>
                  setExcluded((current) => {
                    const next = new Set(current);
                    if (next.has(group.id)) next.delete(group.id);
                    else next.add(group.id);
                    return next;
                  })
                }
              />
              {group.name}
            </label>
          ))}
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              disabled={asking}
              checked={ungrouped}
              onChange={(e) => setUngrouped(e.target.checked)}
            />
            Ungrouped
          </label>
        </div>
      </section>
      {groupsLoaded && (included.length > 0 || ungrouped) ? (
        <ChatThread
          key={scopeKey}
          historyKey={`workspace:${scopeKey}`}
          ask={ask}
          emptyTitle="Ask about your meetings"
          emptyHint="Try: What deadlines did we agree on?"
          footnote="Uses your AI model from Summaries settings. Group selection limits retrieved meeting records; answers use relevant excerpts, not every meeting."
          className="min-h-80 flex-1"
        />
      ) : (
        <p className="text-sm text-af-text-3">
          {groupsLoaded
            ? 'Select a group or ungrouped meetings to start chatting.'
            : 'Loading groups…'}
        </p>
      )}
      {sourceScope === scopeKey && sources.length > 0 && (
        <section
          aria-label="Answer sources"
          className="rounded-2xl border border-af-border p-4"
        >
          <h2 className="mb-2 text-sm font-medium">
            Sources for the latest answer
          </h2>
          <ol className="space-y-1 text-sm">
            {sources.map((s, i) => (
              <li key={`${s.meetingId}-${i}`}>
                [{i + 1}]{' '}
                <Link
                  className="text-af-accent hover:underline"
                  href={`/meeting-details?id=${encodeURIComponent(s.meetingId)}`}
                >
                  {s.meetingTitle}
                </Link>{' '}
                · {s.sourceType}
              </li>
            ))}
          </ol>
        </section>
      )}
    </main>
  );
}
