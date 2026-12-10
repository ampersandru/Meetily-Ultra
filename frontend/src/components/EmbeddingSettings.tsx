'use client';

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import {
  CheckCircle2,
  Cpu,
  Database,
  Download,
  Globe,
  Image as ImageIcon,
  Loader2,
  RefreshCw,
  Sparkles,
  XCircle,
} from 'lucide-react';
import { Button } from '@/components/ui/button';

interface EmbeddingSettingsData {
  provider: 'disabled' | 'local' | 'remote';
  localModelPath: string;
  remoteBaseUrl: string;
  remoteApiKey: string;
  remoteModel: string;
  dimensions: number;
  maxContext: number;
  imageEmbeddingsEnabled: boolean;
}

interface RemoteProbeResult {
  ok: boolean;
  models: string[];
  selectedModel: string;
  dimensions: number;
  maxContext: number;
  imageEmbeddingsEnabled: boolean;
  message: string;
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

export function EmbeddingSettings() {
  const [settings, setSettings] = useState<EmbeddingSettingsData>({
    provider: 'disabled',
    localModelPath: '',
    remoteBaseUrl: '',
    remoteApiKey: '',
    remoteModel: 'embeddinggemma2',
    dimensions: 0,
    maxContext: 2048,
    imageEmbeddingsEnabled: false,
  });
  const [availableModels, setAvailableModels] = useState<string[]>([]);
  const [probe, setProbe] = useState<RemoteProbeResult | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [localStatus, setLocalStatus] = useState<LocalModelStatus | null>(null);
  const [indexStats, setIndexStats] = useState<IndexStats | null>(null);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloadPct, setDownloadPct] = useState<number | null>(null);
  const [indexing, setIndexing] = useState(false);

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
      console.error('Failed to load embedding settings:', e);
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

  const handleSave = async (nextSettings?: EmbeddingSettingsData) => {
    const toSave = nextSettings ?? settings;
    setSaving(true);
    try {
      await invoke('save_embedding_settings', { settings: toSave });
      setSettings(toSave);
      toast.success('Embedding settings saved');
      const st = await invoke<IndexStats>('get_embedding_index_stats');
      setIndexStats(st);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Failed to save embedding settings');
    } finally {
      setSaving(false);
    }
  };

  const handleTestRemote = async () => {
    if (!settings.remoteBaseUrl.trim()) {
      toast.error('Enter a Base URL first');
      return;
    }
    setTesting(true);
    setProbeError(null);
    try {
      const res = await invoke<RemoteProbeResult>('test_remote_embedding_server', {
        baseUrl: settings.remoteBaseUrl,
        apiKey: settings.remoteApiKey || null,
        model: settings.remoteModel || null,
      });
      setProbe(res);
      if (res.models.length > 0) {
        setAvailableModels(res.models);
      }
      const updated: EmbeddingSettingsData = {
        ...settings,
        remoteModel: res.selectedModel || settings.remoteModel,
        dimensions: res.dimensions,
        maxContext: res.maxContext,
        imageEmbeddingsEnabled: res.imageEmbeddingsEnabled,
      };
      setSettings(updated);
      toast.success(res.message);
    } catch (e) {
      const msg = typeof e === 'string' ? e : 'Connection test failed';
      setProbe(null);
      setProbeError(msg);
      toast.error(msg);
    } finally {
      setTesting(false);
    }
  };

  const handleDownloadLocal = async () => {
    setDownloading(true);
    setDownloadPct(0);
    try {
      const status = await invoke<LocalModelStatus>('download_local_embedding_model');
      setLocalStatus(status);
      setSettings((prev) => ({ ...prev, localModelPath: status.path, provider: 'local' }));
      toast.success('Downloaded embeddinggemma2 GGUF');
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Download failed');
    } finally {
      setDownloading(false);
      setDownloadPct(null);
    }
  };

  const handleBackfill = async () => {
    setIndexing(true);
    try {
      const res = await invoke<{ indexedMeetings: number; totalChunks: number; skippedMeetings: number }>(
        'backfill_embeddings',
      );
      toast.success(
        `Indexed ${res.indexedMeetings} meeting(s) (${res.totalChunks} chunks; ${res.skippedMeetings} already indexed)`,
      );
      const st = await invoke<IndexStats>('get_embedding_index_stats');
      setIndexStats(st);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Indexing failed');
    } finally {
      setIndexing(false);
    }
  };

  return (
    <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-5">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 className="flex items-center gap-2 text-[15px] font-semibold text-af-text">
            <Sparkles className="h-4 w-4 text-af-accent" />
            Semantic Search Embeddings (EmbeddingGemma 2)
          </h3>
          <p className="mt-1 text-[13px] text-af-text-3">
            Embed past transcripts, summaries, and notes for hybrid semantic + keyword search and MCP Q&amp;A.
          </p>
        </div>
      </div>

      {/* Provider selector */}
      <div className="grid grid-cols-3 gap-2">
        {(
          [
            { id: 'disabled', label: 'Disabled', icon: XCircle },
            { id: 'local', label: 'Local (CUDA / Metal)', icon: Cpu },
            { id: 'remote', label: 'Remote Server', icon: Globe },
          ] as const
        ).map(({ id, label, icon: Icon }) => {
          const active = settings.provider === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => setSettings((prev) => ({ ...prev, provider: id }))}
              className={`flex items-center justify-center gap-2 rounded-xl border px-3 py-2.5 text-[13px] font-medium transition-colors ${
                active
                  ? 'border-af-accent bg-af-accent/10 text-af-text'
                  : 'border-af-border bg-af-panel text-af-text-2 hover:bg-af-hover'
              }`}
            >
              <Icon className="h-4 w-4" />
              {label}
            </button>
          );
        })}
      </div>

      {/* Local embeddinggemma2 config */}
      {settings.provider === 'local' && (
        <div className="rounded-xl border border-af-border bg-af-panel p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="text-[13px] font-medium text-af-text">
                On-device EmbeddingGemma 2 (GGUF via llama-helper)
              </div>
              <p className="text-[12px] text-af-text-3">
                Uses your local GPU (CUDA / Metal / Vulkan / ROCm) when available, falling back to CPU.
              </p>
            </div>
            {localStatus?.installed ? (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-af-success/15 px-2.5 py-1 text-xs font-medium text-af-success">
                <CheckCircle2 className="h-3.5 w-3.5" />
                Installed ({(localStatus.sizeBytes / (1024 * 1024)).toFixed(0)} MB)
              </span>
            ) : (
              <Button size="sm" variant="secondary" onClick={handleDownloadLocal} disabled={downloading}>
                {downloading ? (
                  <>
                    <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                    Downloading{downloadPct !== null ? ` ${downloadPct}%` : '...'}
                  </>
                ) : (
                  <>
                    <Download className="mr-1.5 h-3.5 w-3.5" />
                    Download embeddinggemma2
                  </>
                )}
              </Button>
            )}
          </div>
          <div>
            <label className="block text-[12px] font-medium text-af-text-2 mb-1">
              GGUF Model Path (optional override)
            </label>
            <input
              type="text"
              value={settings.localModelPath}
              onChange={(e) => setSettings((prev) => ({ ...prev, localModelPath: e.target.value }))}
              placeholder={localStatus?.path || 'models/embeddings/embeddinggemma-2-Q8_0.gguf'}
              className="w-full rounded-lg border border-af-border bg-af-panel-2 px-3 py-1.5 text-[13px] text-af-text"
            />
          </div>
        </div>
      )}

      {/* Remote OpenAI-compatible server config */}
      {settings.provider === 'remote' && (
        <div className="rounded-xl border border-af-border bg-af-panel p-4 space-y-3.5">
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="block text-[12px] font-medium text-af-text-2 mb-1">
                Base URL
              </label>
              <input
                type="url"
                value={settings.remoteBaseUrl}
                onChange={(e) => setSettings((prev) => ({ ...prev, remoteBaseUrl: e.target.value }))}
                placeholder="https://embed.example.com/v1"
                className="w-full rounded-lg border border-af-border bg-af-panel-2 px-3 py-1.5 text-[13px] text-af-text"
              />
            </div>
            <div>
              <label className="block text-[12px] font-medium text-af-text-2 mb-1">
                API Key <span className="text-af-text-4">(optional)</span>
              </label>
              <input
                type="password"
                value={settings.remoteApiKey}
                onChange={(e) => setSettings((prev) => ({ ...prev, remoteApiKey: e.target.value }))}
                placeholder="sk-... (leave empty if none)"
                className="w-full rounded-lg border border-af-border bg-af-panel-2 px-3 py-1.5 text-[13px] text-af-text"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-end gap-2">
            <div className="min-w-[220px] flex-1">
              <label className="block text-[12px] font-medium text-af-text-2 mb-1">
                Model
              </label>
              {availableModels.length > 0 ? (
                <select
                  value={settings.remoteModel}
                  onChange={(e) => setSettings((prev) => ({ ...prev, remoteModel: e.target.value }))}
                  className="w-full rounded-lg border border-af-border bg-af-panel-2 px-3 py-1.5 text-[13px] text-af-text"
                >
                  {!availableModels.includes(settings.remoteModel) && settings.remoteModel && (
                    <option value={settings.remoteModel}>{settings.remoteModel}</option>
                  )}
                  {availableModels.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              ) : (
                <input
                  type="text"
                  value={settings.remoteModel}
                  onChange={(e) => setSettings((prev) => ({ ...prev, remoteModel: e.target.value }))}
                  placeholder="embeddinggemma2"
                  className="w-full rounded-lg border border-af-border bg-af-panel-2 px-3 py-1.5 text-[13px] text-af-text"
                />
              )}
            </div>
            <Button size="sm" variant="secondary" onClick={handleTestRemote} disabled={testing}>
              {testing ? (
                <>
                  <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                  Testing...
                </>
              ) : (
                <>
                  <RefreshCw className="mr-1.5 h-3.5 w-3.5" />
                  Refresh models / Test
                </>
              )}
            </Button>
          </div>

          {/* Probe status panel */}
          {(probe || settings.dimensions > 0) && !probeError && (
            <div className="rounded-lg border border-af-success/30 bg-af-success/10 p-3 text-[12px] space-y-1.5">
              <div className="flex items-center gap-1.5 font-medium text-af-success">
                <CheckCircle2 className="h-3.5 w-3.5" />
                {probe ? probe.message : 'Remote embedding model configured'}
              </div>
              <div className="grid grid-cols-3 gap-2 pt-1 text-af-text-2">
                <div>
                  <span className="text-af-text-4 block">Dimensions</span>
                  <span className="font-mono font-medium text-af-text">
                    {probe?.dimensions ?? settings.dimensions}
                  </span>
                </div>
                <div>
                  <span className="text-af-text-4 block">Max Context</span>
                  <span className="font-mono font-medium text-af-text">
                    {(probe?.maxContext ?? settings.maxContext).toLocaleString()} tokens
                  </span>
                </div>
                <div>
                  <span className="text-af-text-4 block">Image Embeddings</span>
                  <span className="inline-flex items-center gap-1 font-medium text-af-text">
                    <ImageIcon className="h-3 w-3" />
                    {(probe?.imageEmbeddingsEnabled ?? settings.imageEmbeddingsEnabled)
                      ? 'Enabled'
                      : 'Disabled'}
                  </span>
                </div>
              </div>
            </div>
          )}

          {probeError && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-[12px] text-red-400">
              {probeError}
            </div>
          )}
        </div>
      )}

      {/* Footer actions + index stats */}
      <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
        <div className="flex items-center gap-2 text-[12px] text-af-text-3">
          <Database className="h-3.5 w-3.5" />
          {indexStats ? (
            <span>
              {indexStats.indexedMeetings}/{indexStats.totalMeetings} meetings indexed ({indexStats.totalChunks} chunks)
            </span>
          ) : (
            <span>Loading index stats...</span>
          )}
        </div>
        <div className="flex items-center gap-2">
          {settings.provider !== 'disabled' && (
            <Button size="sm" variant="secondary" onClick={handleBackfill} disabled={indexing}>
              {indexing ? (
                <>
                  <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                  Indexing...
                </>
              ) : (
                'Index past meetings'
              )}
            </Button>
          )}
          <Button size="sm" onClick={() => handleSave()} disabled={saving}>
            {saving ? 'Saving...' : 'Save Embedding Settings'}
          </Button>
        </div>
      </div>
    </section>
  );
}
