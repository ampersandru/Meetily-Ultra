import { describe, expect, test, beforeEach } from 'bun:test';
import React from 'react';
import TestRenderer, { act } from 'react-test-renderer';
import {
  HIDE_GUEST_LIVE_KEY,
  readAlwaysHideGuestLive,
  visibleLiveTurns,
  writeAlwaysHideGuestLive,
} from '../src/lib/live-transcript-filter';
import { LiveGuestFilterSetting } from '@/components/LiveGuestFilterSetting';
import { ServerModels } from '@/components/server/ServerModels';

function installStorage() {
  const store = new Map<string, string>();
  const listeners = new Map<string, Set<() => void>>();
  (globalThis as any).localStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
    removeItem: (k: string) => { store.delete(k); },
  };
  (globalThis as any).window = {
    localStorage: (globalThis as any).localStorage,
    addEventListener: (name: string, fn: () => void) => {
      if (!listeners.has(name)) listeners.set(name, new Set());
      listeners.get(name)!.add(fn);
    },
    removeEventListener: (name: string, fn: () => void) => {
      listeners.get(name)?.delete(fn);
    },
    dispatchEvent: (event: Event) => {
      listeners.get(event.type)?.forEach((fn) => fn());
      return true;
    },
  };
}

describe('live guest preference and filtering', () => {
  beforeEach(() => installStorage());

  test('defaults off, persists preference, and preserves named/You turns without mutating source', () => {
    expect(readAlwaysHideGuestLive()).toBe(false);
    writeAlwaysHideGuestLive(true);
    expect(localStorage.getItem(HIDE_GUEST_LIVE_KEY)).toBe('1');
    expect(readAlwaysHideGuestLive()).toBe(true);

    const turns = [
      { id: '1', speaker: 'You', text: 'Hello' },
      { id: '2', speaker: 'Guest', text: 'Uncertain noise' },
      { id: '3', speaker: 'Guest 2', text: 'Short utterance' },
      { id: '4', speaker: 'Alex', text: 'Named speaker' },
    ];
    const filtered = visibleLiveTurns(turns, true);
    expect(filtered.map((t) => t.id)).toEqual(['1', '4']);
    expect(turns.length).toBe(4);
  });

  test('LiveGuestFilterSetting explains Guest semantics and toggles preference', () => {
    let renderer!: TestRenderer.ReactTestRenderer;
    act(() => {
      renderer = TestRenderer.create(<LiveGuestFilterSetting />);
    });
    const text = JSON.stringify(renderer.toJSON());
    expect(text).toContain('Always hide Guest segments when recording');
    expect(text).toContain('unidentified speaker');
    expect(text).toContain('hallucinations');
    const checkbox = renderer.root.findByType('input');
    expect(checkbox.props.checked).toBe(false);
    act(() => {
      checkbox.props.onChange({ target: { checked: true } });
    });
    expect(readAlwaysHideGuestLive()).toBe(true);
  });
});

describe('ServerModels task headings', () => {
  test('renders distinct headings and purposes for summary LLM vs optional TTS', async () => {
    const request = async <T,>() => ([] as unknown as T);
    let summaryRenderer!: TestRenderer.ReactTestRenderer;
    let ttsRenderer!: TestRenderer.ReactTestRenderer;
    await act(async () => {
      summaryRenderer = TestRenderer.create(<ServerModels request={request} task="summary" />);
      ttsRenderer = TestRenderer.create(<ServerModels request={request} task="tts" />);
    });
    const summaryHeading = summaryRenderer.root.findByType('h3').props.children;
    const ttsHeading = ttsRenderer.root.findByType('h3').props.children;
    expect(summaryHeading).toBe('Summaries & Ask AI model (LLM)');
    expect(ttsHeading).toBe('Optional text-to-speech (TTS)');
    expect(JSON.stringify(ttsRenderer.toJSON())).toContain('Read summary aloud');
  });
});
