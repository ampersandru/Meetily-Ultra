'use client';
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Button } from './ui/button';
import { CohereModel, CohereProgress, cohereBusy, cohereLabel } from '@/lib/cohere';

export function CohereModelManager({ selectedModel, mode, onSelect, onModelsChanged, disabled = false }: {
  selectedModel?: string;
  mode: 'live' | 'post-call';
  onSelect: (name: string) => Promise<boolean>;
  onModelsChanged?: () => void;
  disabled?: boolean;
}) {
  const [models, setModels] = useState<CohereModel[]>([]);
  const [runtime, setRuntime] = useState<boolean | null>(null);
  const [progress, setProgress] = useState<CohereProgress | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [quants, setQuants] = useState<Record<string, string>>({ nano: 'Q8_0', full: 'Q8_0' });
  const refresh = useCallback(async () => {
    const [list, ready] = await Promise.all([
      invoke<CohereModel[]>('cohere_get_available_models'), invoke<boolean>('cohere_runtime_ready'),
    ]);
    setModels(list); setRuntime(ready);
  }, []);
  useEffect(() => {
    let disposed = false;
    const apply = (p: CohereProgress | null) => {
      if (disposed) return;
      setProgress(p);
      if (p?.phase === 'ready') { void refresh(); onModelsChanged?.(); }
      if (p?.phase === 'error') setError(p.error || 'Cohere download failed');
    };
    // Subscribe before snapshot so a finishing native transfer cannot disappear
    // across Settings navigation. Download completion never activates a model.
    const subscription = listen<CohereProgress>('cohere-download-progress', e => apply(e.payload));
    void subscription.then(() => invoke<CohereProgress | null>('cohere_download_status')).then(apply).catch(e => { if (!disposed) setError(String(e)); });
    void refresh().catch(e => { if (!disposed) setError(String(e)); });
    return () => { disposed = true; void subscription.then(unlisten => unlisten()); };
  }, [refresh, onModelsChanged]);
  useEffect(() => {
    const selected = models.find(m => m.name === selectedModel);
    if (selected) setQuants(old => ({ ...old, [selected.family]: selected.quant }));
  }, [models, selectedModel]);
  const download = async (model: CohereModel) => {
    setError(''); setBusy(true);
    try { await invoke('cohere_download_model', { name: model.name }); await refresh(); onModelsChanged?.(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  return <div className="space-y-3 rounded-xl border border-[var(--af-border-strong)] p-4">
    <h4 className="font-semibold">Cohere Transcribe 2 <span className="text-xs font-normal text-af-warning">Experimental</span></h4>
    <p className="text-sm text-muted-foreground">Local transcription in 14 languages with word timestamps. Nano is smaller; full favors accuracy. Live transcription processes speech chunks, rather than native streaming. Vocabulary hints are not supported.</p>
    {runtime === false && <p role="alert" className="text-sm text-af-warning">The Cohere runtime is missing from this build. Model downloads alone cannot enable transcription.</p>}
    {(['nano', 'full'] as const).map(family => {
      const choices = models.filter(m => m.family === family);
      const model = choices.find(m => m.quant === quants[family]);
      return <div key={family} className="flex flex-wrap items-center gap-3 rounded-lg border p-3">
        <div className="min-w-40 flex-1"><p className="font-medium">{family === 'nano' ? 'Cohere Nano · 450M' : 'Cohere Transcribe 2 · 2B'}</p>
          <p className="text-xs text-muted-foreground">{model ? `${model.size_mb} MB · ${model.status === 'Available' ? 'Downloaded' : 'Not downloaded'}` : 'Loading models…'}</p>
        </div>
        <label className="text-xs">Quantization
          <select aria-label={`${family} quantization for ${mode}`} className="ml-2 rounded border bg-[var(--af-panel)] p-2" value={quants[family]} onChange={e => setQuants(q => ({ ...q, [family]: e.target.value }))}>
            {choices.map(m => <option key={m.name} value={m.quant}>{m.quant}{m.quant === 'Q8_0' ? ' · recommended for word timing' : ''}</option>)}
          </select>
        </label>
        {model && (model.status === 'Available'
          ? <Button variant={selectedModel === model.name ? 'secondary' : 'outline'} disabled={disabled || busy || !runtime} aria-label={`Use ${cohereLabel(model)} for ${mode}`} onClick={async () => { setBusy(true); setError(''); try { await onSelect(model.name); } catch (e) { setError(String(e)); } finally { setBusy(false); } }}>{selectedModel === model.name ? `Selected for ${mode}` : `Use for ${mode}`}</Button>
          : <Button disabled={busy || cohereBusy(progress)} onClick={() => void download(model)}>Download</Button>)}
      </div>;
    })}
    {cohereBusy(progress) && <p role="status" className="text-xs">{progress?.model}: {progress?.phase} {progress?.percent}% · Keep Ultra open; navigation is safe.</p>}
    {error && <p role="alert" className="text-sm text-af-danger">{error}</p>}
  </div>;
}
