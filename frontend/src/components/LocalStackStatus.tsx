'use client';

/**
 * Settings → Local stack. Live snapshot of what is loaded on this machine:
 * Whisper/Parakeet STT, disk use, idle unload, free-all memory.
 */

import {LocalModelInventory} from './LocalModelInventory';
import {isRemoteLibrary} from '@/lib/library-session';
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@/lib/desktop-api';
import { toast } from 'sonner';
import { Cpu, HardDrive, RefreshCw, Trash2, Zap, Shield, Network } from 'lucide-react';
import {
  formatWhisperBackend,
  getWhisperBackend,
  type TranscriptionAccelerationStatus,
} from '@/lib/transcription-acceleration';

type StackStatus = TranscriptionAccelerationStatus & {
  recording: boolean;
  liveConfig?: { provider: string; model: string };
  postCallConfig?: { provider: string; model: string };
  cohere?: { loaded: boolean; model: string | null; backend: string | null; lastModel?: string; lastBackend?: string; lastInferenceSecs?: number };
  embeddings?: { selected: boolean; enabled: boolean; installed: boolean; loaded: boolean; model: string | null; backend: string; projectorInstalled?: boolean; projectorModel?: string; imageIndexingEnabled?: boolean };
  whisper: { loaded: boolean; model: string | null };
  parakeet: { loaded: boolean; model: string | null; backend: 'CPU' | 'DirectML' };
  sttIdleUnloadSecs: number;
  llmIdleUnloadSecs: number;
  sttLastUnloadSecs?: number;
  llmLastUnloadSecs?: number;
  modelsDirBytes?: number;
  dataDirBytes?: number;
  modelsDir?: string;
  vramHintMb?: number;
  networkPolicy?: string;
  networkNote?: string;
};

function Pill({ ok, label }: { ok: boolean; label: string }) {
  return (
    <span
      className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${
        ok
          ? 'bg-af-success/15 text-af-success'
          : 'bg-[var(--af-panel-2)] text-[var(--af-text-3)]'
      }`}
    >
      {label}
    </span>
  );
}

function formatBytes(n?: number): string {
  if (n == null || n <= 0) return '—';
  const gb = n / (1024 ** 3);
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = n / (1024 ** 2);
  return `${mb.toFixed(0)} MB`;
}

function formatAgo(unixSecs?: number): string {
  if (!unixSecs) return 'never';
  const ago = Math.max(0, Math.floor(Date.now() / 1000) - unixSecs);
  if (ago < 60) return `${ago}s ago`;
  if (ago < 3600) return `${Math.floor(ago / 60)}m ago`;
  if (ago < 86400) return `${Math.floor(ago / 3600)}h ago`;
  return `${Math.floor(ago / 86400)}d ago`;
}

export function LocalStackStatus({afterStack}:{afterStack?:React.ReactNode}) {
  const [status, setStatus] = useState<StackStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [loadError,setLoadError]=useState('');
  const whisperBackend = getWhisperBackend(status);
  const whisperBackendLabel = whisperBackend
    ? formatWhisperBackend(whisperBackend)
    : 'Detecting...';
  const parakeetBackend = status?.parakeet.backend ?? 'CPU';

  const refresh = useCallback(async () => {
    try {
      const s = await invoke<StackStatus>('get_local_stack_status');
      setStatus(s);setLoadError('');
    } catch (e) {
      // Poll failures are shown once in place, not as repeating error toasts.
      setLoadError(String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), 5000);
    return () => clearInterval(t);
  }, [refresh]);

  const unloadStt = async () => {
    setBusy(true);
    try {
      await invoke('force_unload_stt_models');
      toast.success('STT models unloaded');
      await refresh();
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Unload failed (recording in progress?)');
    } finally {
      setBusy(false);
    }
  };

  const freeAll = async () => {
    setBusy(true);
    try {
      await invoke('force_unload_all_models');
      toast.success('Freed STT + local LLM memory');
      await refresh();
    } catch (e) {
      toast.error(typeof e === 'string' ? e : 'Free-all failed (recording in progress?)');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <h3 className="text-base font-semibold text-[var(--af-text)]">Local stack</h3>
        <p className="mt-1 text-sm text-[var(--af-text-3)]">
          Saved transcription selections and models currently loaded on this PC. Cohere backend is reported by actual inference.
        </p>
      </div>

      {loadError&&<p role="alert" className="text-sm text-af-danger">Local runtime status unavailable: {loadError}</p>}

      <div className="grid gap-3 sm:grid-cols-2">
        {(status?.embeddings?.selected||status?.embeddings?.installed||status?.embeddings?.loaded) && <div className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
          <h4 className="mb-2 flex items-center gap-2 text-sm font-medium text-af-text"><Cpu size={16} /> Local EmbeddingGemma 2</h4>
          <div className="flex flex-wrap gap-2"><Pill ok={status.embeddings.loaded} label={status.embeddings.loaded ? 'Helper active' : 'Unloaded'} /><Pill ok={status.embeddings.installed} label={status.embeddings.installed ? 'Installed' : 'Not installed'} /><Pill ok={status.embeddings.enabled} label={status.embeddings.enabled ? 'Search enabled' : 'Search disabled'} /></div>
          <p className="mt-2 text-xs text-af-text-3">{status.embeddings.model} · {status.embeddings.backend} build</p>
          <p className="mt-2 text-xs text-af-text-3">Image projector: {status.embeddings.projectorInstalled ? 'Installed' : 'Not installed'} · {status.embeddings.projectorModel || 'mmproj-Q8_0.gguf'} · {status.embeddings.imageIndexingEnabled ? 'Image indexing enabled' : 'Image indexing disabled'}</p>
        </div>}
        {(['live', 'post-call'] as const).map(mode => {
          const config = mode === 'live' ? status?.liveConfig : status?.postCallConfig;
          const engine = config?.provider === 'cohere' ? status?.cohere : config?.provider === 'parakeet' ? status?.parakeet : (config?.provider === 'whisper' || config?.provider === 'localWhisper') ? status?.whisper : undefined;
          const loaded = !!engine?.loaded && engine.model === config?.model;
          const backend = config?.provider === 'cohere' ? (loaded ? status?.cohere?.backend : null)
            : config?.provider === 'parakeet' ? parakeetBackend : (config?.provider === 'whisper' || config?.provider === 'localWhisper') ? whisperBackendLabel : null;
          const label = config?.provider === 'cohere' ? 'Cohere Transcribe 2' : config?.provider === 'parakeet' ? 'Parakeet' : (config?.provider === 'whisper' || config?.provider === 'localWhisper') ? 'Whisper' : config?.provider;
          return <div key={mode} className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
            <div className="mb-2 flex items-center gap-2 text-sm font-medium text-[var(--af-text)]">
              <Cpu size={16} className="text-af-accent" /> {mode === 'live' ? 'Live' : 'Post-call'} STT{label ? ` (${label})` : ''}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Pill ok={loaded} label={loaded ? 'Loaded' : 'Unloaded'} />
              {backend && <Pill ok={backend !== 'CPU'} label={backend} />}
              {loaded && config?.provider === 'cohere' && !backend && <span className="text-xs">Backend pending first inference</span>}
            </div>
            <p className="mt-2 break-all text-xs text-[var(--af-text-2)]">{config?.model || 'No saved selection'}</p>
          </div>;
        })}

        <div className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium text-[var(--af-text)]">
            <HardDrive size={16} className="text-af-accent" /> Disk
          </div>
          <p className="text-xs text-[var(--af-text-2)]">
            Models: <strong>{formatBytes(status?.modelsDirBytes)}</strong>
            {' · '}
            App data: <strong>{formatBytes(status?.dataDirBytes)}</strong>
          </p>
          {status?.modelsDir && (
            <p className="mt-1 truncate text-[11px] text-[var(--af-text-3)]" title={status.modelsDir}>
              {status.modelsDir}
            </p>
          )}
        </div>

        <div className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium text-[var(--af-text)]">
            <Cpu size={16} className="text-af-accent" /> Transcription acceleration
          </div>
          <div className="space-y-2 text-xs text-[var(--af-text-2)]">
            <div className="flex items-center justify-between gap-3">
              <span>Whisper</span>
              <Pill
                ok={whisperBackend != null && whisperBackend !== 'CPU'}
                label={status?.whisper.loaded ? `${whisperBackendLabel} active` : whisperBackendLabel}
              />
            </div>
            <div className="flex items-center justify-between gap-3">
              <span>Parakeet</span>
              <Pill ok={parakeetBackend === 'DirectML'} label={parakeetBackend === 'DirectML' ? 'DirectML encoder' : 'CPU'} />
            </div>
            <div className="flex items-center justify-between gap-3">
              <span>Cohere Transcribe 2</span>
              <Pill
                ok={/^(CUDA|Metal|Vulkan)/i.test(status?.cohere?.backend ?? status?.cohere?.lastBackend ?? '')}
                label={(() => {
                  const backend = status?.cohere?.backend ?? status?.cohere?.lastBackend;
                  const label = backend?.startsWith('CUDA') ? `NVIDIA CUDA (${backend})` : backend;
                  return label ? `${label}${status?.cohere?.loaded && status.cohere.backend ? ' active' : ' · last used'}` : 'Not observed yet';
                })()}
              />
            </div>
          </div>
          <p className="mt-2 text-[11px] text-[var(--af-text-3)]">
            Cohere: {status?.cohere?.loaded ? status.cohere.model : 'Unloaded'}.
            Last inference: {status?.cohere?.lastModel || 'none'} · {status?.cohere?.lastBackend || 'backend not observed'} · {formatAgo(status?.cohere?.lastInferenceSecs)}.
          </p>
          {parakeetBackend === 'DirectML' && <p className="mt-1 text-[11px] text-[var(--af-text-3)]">
            Parakeet sends supported encoder operations to DirectML. Its decoder and preprocessor use CPU.
          </p>}
        </div>

        <div className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium text-[var(--af-text)]">
            <RefreshCw size={16} className="text-[var(--af-text-3)]" /> Idle unload
          </div>
          <p className="text-xs text-[var(--af-text-2)]">
            STT after {status?.sttIdleUnloadSecs ?? '—'}s · LLM after{' '}
            {status?.llmIdleUnloadSecs ?? '—'}s
          </p>
          <p className="mt-1 text-[11px] text-[var(--af-text-3)]">
            Last STT unload: {formatAgo(status?.sttLastUnloadSecs)} · Last LLM unload:{' '}
            {formatAgo(status?.llmLastUnloadSecs)}
          </p>
          {status?.recording && (
            <p className="mt-1 text-xs text-af-warning">Recording — unload is paused.</p>
          )}
        </div>

        <div className="rounded-2xl border border-af-border bg-af-panel-2/40 p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium text-[var(--af-text)]">
            <Network size={16} className="text-af-success" /> Network
          </div>
          <div className="flex items-center gap-2">
            <Shield size={14} className="text-af-success" />
            <Pill ok label={isRemoteLibrary()?"Server connected · native model status":"Local-first · no telemetry"} />
          </div>
          <p className="mt-2 text-xs text-[var(--af-text-3)]">
            {isRemoteLibrary()?'Meeting data can transfer to your selected server. Model status and unload controls on this tab apply only to this computer.':'This tab reports native models. Server transfers and compatible endpoints follow your configured processing settings; previously queued transfers can continue.'}
          </p>
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => void refresh()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--af-border-strong)] px-3 py-2 text-sm text-[var(--af-text-2)] hover:bg-[var(--af-hover)]"
        >
          <RefreshCw size={14} /> Refresh
        </button>
        <button
          type="button"
          disabled={busy || !!status?.recording}
          onClick={() => void unloadStt()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--af-border-strong)] px-3 py-2 text-sm text-[var(--af-text-2)] hover:bg-[var(--af-hover)] disabled:opacity-40"
        >
          <Trash2 size={14} /> Unload STT
        </button>
        <button
          type="button"
          disabled={busy || !!status?.recording}
          onClick={() => void freeAll()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--af-accent)] px-3 py-2 text-sm font-medium text-white hover:brightness-110 disabled:opacity-40"
        >
          <Trash2 size={14} /> Free all memory
        </button>
      </div>
      {afterStack}
      <LocalModelInventory runtime={status}/>
    </div>
  );
}

export default LocalStackStatus;
