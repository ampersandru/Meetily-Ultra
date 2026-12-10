'use client';

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import {
  CheckCircle2,
  Cpu,
  Database,
  Download,
  Loader2,
  RefreshCw,
  Search,
  Sparkles,
} from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';

type SearchMode = 'hybrid' | 'keyword' | 'semantic';

interface EmbeddingSettingsData {
  provider: 'disabled' | 'local' | 'remote';
  localModelPath: string;
  remoteBaseUrl: string;
  remoteApiKey: string;
  remoteModel: string;
  dimensions: number;
  maxContext: number;
  imageEmbeddingsEnabled: boolean;
  semanticSearchEnabled: boolean;
  defaultSearchMode: SearchMode;
}

interface LocalModelStatus {
  installed: boolean;
  path: string;
  sizeBytes: number;
  filename: string;
  downloadUrl: string;
}

interface IndexStats {
  totalMeetings: number;
  indexedMeetings: number;
  totalChunks: number;
  activeModelId: string | null;
}

export function SearchSettings() {
  const [settings, setSettings] = useState<EmbeddingSettingsData>({
    provider: 'disabled',
    localModelPath: '',
    remoteBaseUrl: '',
    remoteApiKey: '',
    remoteModel: 'embeddinggemma2',
    dimensions: 0,
    maxContext: 2048,
    imageEmbeddingsEnabled: false,
    semanticSearchEnabled: true,
    defaultSearchMode: 'hybrid',
  });
  const [localStatus, setLocalStatus] = useState<LocalModelStatus | null>(null);
  const [indexStats, setIndexStats] = useState<IndexStats | null>(null);
  const [saving, setSaving] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloadPct, setDownloadPct] = useState<number | null>(null);
  const [reindexing, setReindexing] = useState(false);

  const loadAll = useCallback(async () => {
    try {
      const [s, ls, st] = await Promise.all([
        invoke<EmbeddingSettingsData>('get_embedding_settings'),
        invoke<LocalModelStatus>('get_local_embedding_model_status'),
        invoke<IndexStats>('get_embedding_index_stats'),
      ]);
      setSettings(s);
      setLocalStatus(ls);
      setIndexStats(st);
    } catch (e) {
      console.error('Failed to load search settings:', e);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<{ percent?: number }>('embedding-model-download-progress', (ev) => {
          if (typeof ev.payload?.percent === 'number') {
            setDownloadPct(Math.round(ev.payload.percent));
          }
        }),
      )
      .then((unlisten) => {
        cleanup = unlisten;
      })
      .catch(() => {});
    return () => cleanup?.();
  }, []);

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

  const handleDownloadLocal = async () => {
    setDownloading(true);
    setDownloadPct(0);
    try {
      const status = await invoke<LocalModelStatus>('download_local_embedding_model');
      setLocalStatus(status);
      const next: EmbeddingSettingsData = {
        ...settings,
        localModelPath: status.path,
        provider: 'local',
        semanticSearchEnabled: true,
      };
      await persist(next, 'Downloaded and enabled local EmbeddingGemma 2');
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Download failed');
    } finally {
      setDownloading(false);
      setDownloadPct(null);
    }
  };

  const handleRescanAndReindex = async () => {
    setReindexing(true);
    try {
      const res = await invoke<{
        indexedMeetings: number;
        totalChunks: number;
        skippedMeetings: number;
      }>('backfill_embeddings', { force: true });
      toast.success(
        `Reindexed ${res.indexedMeetings} meeting(s) and notes (${res.totalChunks} chunks)`,
      );
      const st = await invoke<IndexStats>('get_embedding_index_stats');
      setIndexStats(st);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Reindex failed');
    } finally {
      setReindexing(false);
    }
  };

  const hasProvider = settings.provider !== 'disabled';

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
              Find meetings, transcripts, summaries, and notes by meaning — even when exact words differ.
            </p>
          </div>
          <Switch
            checked={settings.semanticSearchEnabled}
            disabled={saving}
            onCheckedChange={(checked) => {
              void persist(
                { ...settings, semanticSearchEnabled: checked },
                checked ? 'Semantic search enabled' : 'Semantic search disabled',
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
                  <div className="mt-1 text-[11px] text-af-text-3">{opt.desc}</div>
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {/* Local EmbeddingGemma 2 download & status */}
      <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <h3 className="flex items-center gap-2 text-[15px] font-semibold text-af-text">
              <Cpu className="h-4 w-4 text-af-accent" />
              Local EmbeddingGemma 2
            </h3>
            <p className="mt-1 text-[13px] leading-relaxed text-af-text-3">
              Downloads Google&apos;s EmbeddingGemma 2 (Q8_0 GGUF, ~320 MB) to run completely on-device via{' '}
              <code className="text-[12px]">llama-helper</code> with GPU acceleration (CUDA / Metal / Vulkan / ROCm) or CPU fallback.
              No transcripts or notes leave your computer. To use a remote embedding server instead, configure it in the{' '}
              <strong>Semantic Search Embeddings</strong> section below.
            </p>
          </div>
          {localStatus?.installed ? (
            <span className="inline-flex items-center gap-1.5 rounded-full bg-af-success/15 px-2.5 py-1 text-xs font-medium text-af-success">
              <CheckCircle2 className="h-3.5 w-3.5" />
              Downloaded ({(localStatus.sizeBytes / (1024 * 1024)).toFixed(0)} MB)
            </span>
          ) : (
            <span className="inline-flex items-center rounded-full bg-af-panel px-2.5 py-1 text-xs font-medium text-af-text-3">
              {downloading
                ? `Downloading${downloadPct !== null ? ` ${downloadPct}%` : '...'}`
                : 'Not downloaded'}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-af-border bg-af-panel px-4 py-3">
          <div className="text-[12px] text-af-text-3 truncate">
            {localStatus?.installed ? (
              <span>
                Active provider:{' '}
                <strong className="text-af-text">
                  {settings.provider === 'local'
                    ? 'Local EmbeddingGemma 2'
                    : settings.provider === 'remote'
                      ? `Remote (${settings.remoteModel})`
                      : 'Disabled'}
                </strong>
              </span>
            ) : (
              <span>File: {localStatus?.filename || 'embeddinggemma-2-Q8_0.gguf'}</span>
            )}
          </div>
          <div className="flex items-center gap-2">
            {!localStatus?.installed ? (
              <Button size="sm" onClick={handleDownloadLocal} disabled={downloading}>
                {downloading ? (
                  <>
                    <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                    Downloading{downloadPct !== null ? ` ${downloadPct}%` : '...'}
                  </>
                ) : (
                  <>
                    <Download className="mr-1.5 h-3.5 w-3.5" />
                    Download &amp; Use Locally
                  </>
                )}
              </Button>
            ) : (
              <Button
                size="sm"
                variant={settings.provider === 'local' ? 'secondary' : 'default'}
                disabled={saving || settings.provider === 'local'}
                onClick={() =>
                  void persist(
                    { ...settings, provider: 'local', semanticSearchEnabled: true },
                    'Switched to local EmbeddingGemma 2',
                  )
                }
              >
                {settings.provider === 'local' ? 'Using Local Model' : 'Use Local Model'}
              </Button>
            )}
          </div>
        </div>
      </section>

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
            disabled={reindexing || !hasProvider}
            onClick={handleRescanAndReindex}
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
            Download local EmbeddingGemma 2 above or configure a remote server below to enable indexing.
          </p>
        )}
      </section>
    </div>
  );
}
