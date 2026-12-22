'use client';

import { DocumentIndexSettings } from './DocumentIndexSettings';
import { ImageIndexSettings } from './ImageIndexSettings';
import { useCallback, useEffect, useState } from 'react';
import { invoke as transportInvoke } from '@/lib/desktop-api';
import {invoke as nativeInvoke} from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Database, Loader2, RefreshCw, Search, Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import {
  EmbeddingSettings,
  type EmbeddingSettingsData,
} from './EmbeddingSettings';

type SearchMode = 'hybrid' | 'keyword' | 'semantic';

interface IndexStats {
  totalMeetings: number;
  indexedMeetings: number;
  totalChunks: number;
  activeModelId: string | null;
}

export function SearchSettings({deviceOnly=false,localOnly=false}:{deviceOnly?:boolean;localOnly?:boolean}={}) {
  const invoke=deviceOnly?nativeInvoke:transportInvoke;
  const [settings, setSettings] = useState<EmbeddingSettingsData>({
    provider: 'local',
    localModelPath: '',
    remoteBaseUrl: '',
    remoteApiKey: '',
    remoteModel: 'embeddinggemma2',
    dimensions: 0,
    maxContext: 2048,
    imageEmbeddingsEnabled: false,
    semanticSearchEnabled: false,
    defaultSearchMode: 'hybrid',
    autoIndexAfterProcessing: false,
  });
  const [indexing,setIndexing]=useState(false);
  useEffect(()=>{let active=true;const poll=()=>void invoke<string[]>("get_indexing_meetings").then(ids=>{if(active)setIndexing(ids.length>0);}).catch(()=>{});poll();const timer=setInterval(poll,1000);return()=>{active=false;clearInterval(timer);};},[]);
  const [indexStats, setIndexStats] = useState<IndexStats | null>(null);
  const [saving, setSaving] = useState(false);
  const [reindexing, setReindexing] = useState(false);

  const loadAll = useCallback(async () => {
    try {
      const [s, st] = await Promise.all([
        invoke<EmbeddingSettingsData>('get_embedding_settings'),
        invoke<IndexStats>('get_embedding_index_stats'),
      ]);
      setSettings(s);
      setIndexStats(st);
    } catch (e) {
      console.error('Failed to load search settings:', e);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    void invoke<IndexStats>('get_embedding_index_stats')
      .then(setIndexStats)
      .catch(() => {});
  }, [settings.provider, settings.remoteModel, settings.localModelPath]);

  const persist = async (next: EmbeddingSettingsData, message?: string) => {
    setSaving(true);
    try {
      await invoke('save_embedding_settings', { settings: next });
      setSettings(next);
      const st = await invoke<IndexStats>('get_embedding_index_stats');
      setIndexStats(st);
      if (message) toast.success(message);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Failed to save search settings');
    } finally {
      setSaving(false);
    }
  };

  const handleRescanAndReindex = async (force: boolean) => {
    setReindexing(true);
    try {
      const res = await invoke<{
        indexedMeetings: number;
        totalChunks: number;
        skippedMeetings: number;
        failedMeetings: number;
        firstError?: string;
      }>('backfill_embeddings', { force });
      const message = `Indexed ${res.indexedMeetings} meeting(s) (${res.totalChunks} chunks; ${res.failedMeetings} failed)`;
      if (res.failedMeetings) toast.error(`${message}: ${res.firstError || "Indexing failed"}`);
      else toast.success(message);
      const st = await invoke<IndexStats>('get_embedding_index_stats');
      setIndexStats(st);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Reindex failed');
    } finally {
      setReindexing(false);
    }
  };

  const hasProvider =
    settings.semanticSearchEnabled && settings.provider !== 'disabled';

  return (
    <div className="space-y-5">
      {/* Enable/disable semantic search + default search mode */}
      <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-4">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h3 className="flex items-center gap-2 text-[15px] font-semibold text-af-text">
              <Sparkles className="h-4 w-4 text-af-accent" />
              Semantic Search
            </h3>
            <p className="mt-1 text-[13px] text-af-text-3">
              Find meetings, transcripts, summaries, and notes by meaning — even
              when exact words differ.
            </p>
          </div>
          <Switch
            aria-label="Semantic Search"
            checked={settings.semanticSearchEnabled}
            disabled={saving}
            onCheckedChange={(checked) => {
              void persist(
                { ...settings, semanticSearchEnabled: checked },
                checked
                  ? 'Semantic search enabled'
                  : 'Semantic search disabled',
              );
            }}
          />
        </div>

        <div className="pt-1">
          <div className="text-[12px] font-medium text-af-text-2 mb-2">
            Default search method
          </div>
          <div className="grid grid-cols-3 gap-2">
            {(
              [
                {
                  id: 'hybrid',
                  label: 'Hybrid',
                  desc: 'Combines keyword + semantic (recommended)',
                },
                {
                  id: 'keyword',
                  label: 'Keyword',
                  desc: 'Exact text and title matches only',
                },
                {
                  id: 'semantic',
                  label: 'Semantic',
                  desc: 'Vector similarity by meaning only',
                },
              ] as const
            ).map((opt) => {
              const active = settings.defaultSearchMode === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  disabled={saving}
                  onClick={() =>
                    void persist(
                      { ...settings, defaultSearchMode: opt.id },
                      `Default search set to ${opt.label}`,
                    )
                  }
                  className={`rounded-xl border p-3 text-left transition-colors ${
                    active
                      ? 'border-af-accent bg-af-accent/10 text-af-text'
                      : 'border-af-border bg-af-panel text-af-text-2 hover:bg-af-hover'
                  }`}
                >
                  <div className="flex items-center gap-1.5 text-[13px] font-medium">
                    <Search className="h-3.5 w-3.5" />
                    {opt.label}
                  </div>
                  <div className="mt-1 text-[11px] text-af-text-3">
                    {opt.desc}
                  </div>
                </button>
              );
            })}
          </div>
        </div>
        <div className="flex items-center justify-between gap-4 border-t border-af-border pt-4">
          <div>
            <h4 className="text-sm font-medium text-af-text">
              Automatically index completed meetings
            </h4>
            <p className="text-xs text-af-text-3">
              Update the search index after post-call transcription and AI
              summary finish.
            </p>
          </div>
          <Switch
            aria-label="Automatically index completed meetings"
            checked={settings.autoIndexAfterProcessing}
            disabled={saving}
            onCheckedChange={(checked) =>
              void persist({ ...settings, autoIndexAfterProcessing: checked })
            }
          />
        </div>
      </section>

      <ImageIndexSettings settings={settings} onChanged={loadAll} />
      <DocumentIndexSettings />

      <EmbeddingSettings localOnly={localOnly} deviceOnly={deviceOnly} settings={settings} setSettings={setSettings} />

      {/* Rescan & reindex all meetings and notes */}
      <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 className="flex items-center gap-2 text-[15px] font-semibold text-af-text">
              <Database className="h-4 w-4 text-af-accent" />
              Search Index
            </h3>
            <p className="mt-1 text-[13px] text-af-text-3">
              {indexStats
                ? `${indexStats.indexedMeetings} of ${indexStats.totalMeetings} meetings indexed (${indexStats.totalChunks} chunks).`
                : 'Loading index status...'}
            </p>
          </div>
          <Button
            size="sm"
            variant="secondary"
            disabled={reindexing || indexing || !hasProvider}
            onClick={() => void handleRescanAndReindex(false)}
          >
            Reindex Missing Meetings
          </Button>
          <Button
            size="sm"
            variant="secondary"
            disabled={reindexing || indexing || !hasProvider}
            onClick={() => void handleRescanAndReindex(true)}
          >
            {reindexing ? (
              <>
                <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                Rescanning &amp; reindexing...
              </>
            ) : (
              <>
                <RefreshCw className="mr-1.5 h-3.5 w-3.5" />
                Rescan &amp; Reindex All Meetings &amp; Notes
              </>
            )}
          </Button>
        </div>
        {!hasProvider && (
          <p className="text-[12px] text-af-text-4">
            Enable semantic search and select a local model or remote server to
            index meetings.
          </p>
        )}
      </section>
    </div>
  );
}
