'use client';
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@/lib/desktop-api';
import { listen } from '@/lib/desktop-events';
import { Button } from './ui/button';
import { CohereModel, CohereProgress, cohereBusy, cohereLabel } from '@/lib/cohere';

export function CohereModelManager({ selectedModel, mode, onSelect, onModelsChanged, disabled = false, active = false, activeOnly = false, allowUninstall = false, compactDownloads = false }: {
  compactDownloads?: boolean;
  selectedModel?: string;
  mode: 'live' | 'post-call' | 'downloads';
  active?: boolean;
  activeOnly?: boolean;
  allowUninstall?: boolean;
  onSelect?: (name: string) => Promise<boolean>;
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
    setModels(Array.isArray(list) ? list : []); setRuntime(ready);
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
  const downloads = mode === 'downloads';
  const select = async (name: string) => {
    if (!onSelect || disabled || busy || runtime !== true) return;
    setBusy(true); setError('');
    try { await onSelect(name); } catch (e) { setError(String(e)); } finally { setBusy(false); }
  };
  const chooseEngine = () => {
    const preferred = models.find(m => m.name === selectedModel)
      ?? models.find(m => m.family === 'nano' && m.quant === 'Q8_0' && m.status === 'Available')
      ?? models.find(m => m.status === 'Available')
      ?? models.find(m => m.family === 'nano' && m.quant === 'Q8_0');
    if (preferred) void select(preferred.name);
  };
  if (downloads && activeOnly && !cohereBusy(progress)) return null;
  const selected = models.find(m => m.name === selectedModel);
  return <div className={compactDownloads&&downloads?"space-y-3":`space-y-3 rounded-xl border p-4 transition-colors ${!downloads && active
    ? 'border-[var(--af-accent)] bg-[var(--af-accent-soft)] ring-1 ring-af-accent/50'
    : 'border-[var(--af-border-strong)] bg-[var(--af-panel-2)]'} ${!downloads && !disabled ? 'cursor-pointer hover:border-[var(--af-accent)]' : ''}`}
    role={downloads ? undefined : 'button'} tabIndex={downloads ? undefined : 0}
    aria-label={downloads ? 'Cohere model downloads' : `Cohere Transcribe 2 for ${mode}`}
    aria-pressed={downloads ? undefined : active}
    onClick={downloads ? undefined : chooseEngine}
    onKeyDown={downloads ? undefined : e => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); chooseEngine(); } }}>
    {!(downloads&&compactDownloads)&&<><div className="flex flex-wrap items-center justify-between gap-3">
      <h4 className="font-semibold">Cohere Transcribe 2 <span className="text-xs font-normal text-af-warning">Experimental</span></h4>
      {!downloads && <span className={active ? 'rounded-full border border-af-accent/40 bg-af-accent/10 px-2.5 py-1 text-xs text-af-accent' : 'text-xs text-muted-foreground'}>
        {active ? `Selected for ${mode}` : 'Click to select'}
      </span>}
    </div>
    <p className="text-sm text-muted-foreground">Local transcription in 14 languages with word timestamps. Nano is smaller; full favors accuracy. Live transcription processes speech chunks, rather than native streaming. Vocabulary hints are not supported.</p>
    </>}
    {!downloads && active && selected && <p className="text-xs text-muted-foreground">Using {cohereLabel(selected)}{selected.status !== 'Available' ? ' · download required' : ''}</p>}
    {runtime === false && (active || downloads) && <p role="alert" className="text-sm text-af-warning">The Cohere runtime is missing from this build. Model downloads alone cannot enable transcription.</p>}
    {(active || downloads) && <div className="space-y-3" onClick={e => e.stopPropagation()} onKeyDown={e => e.stopPropagation()}>
      {(['nano', 'full'] as const).map(family => {
        const choices = models.filter(m => m.family === family);
        const model = choices.find(m => m.quant === quants[family]);
        const checked = !!model && selectedModel === model.name;
        return <div key={family} className={`flex flex-wrap items-center gap-3 rounded-lg border p-3 ${!downloads && checked ? 'border-af-accent bg-af-accent/5' : ''}`}>
          <label className="flex min-w-40 flex-1 cursor-pointer items-center gap-2">
            {!downloads && <input type="radio" name={`cohere-${mode}-family`} aria-label={`${family} model for ${mode}`} checked={checked} disabled={disabled || busy || !model} onChange={() => { if (model) void select(model.name); }} />}
            <span><span className="block font-medium">{family === 'nano' ? 'Cohere Nano · 450M' : 'Cohere Transcribe 2 · 2B'}</span>
              <span className="text-xs text-muted-foreground">{model ? `${model.size_mb} MB · ${model.status === 'Available' ? 'Downloaded' : 'Not downloaded'}` : 'Loading models…'}</span></span>
          </label>
          {!(downloads&&compactDownloads)&&<label className="text-xs">Quantization
            <select aria-label={`${family} quantization for ${mode}`} className="ml-2 rounded border bg-[var(--af-panel)] p-2" value={quants[family]} disabled={disabled || busy} onChange={e => {
              const quant = e.target.value; setQuants(q => ({ ...q, [family]: quant }));
              const next = choices.find(m => m.quant === quant); if (!downloads && next) void select(next.name);
            }}>
              {choices.map(m => <option key={m.name} value={m.quant}>{m.quant}{m.quant === 'Q8_0' ? ' · recommended for word timing' : ''}</option>)}
            </select>
          </label>}
          {model?.status === 'Missing' && <Button disabled={busy || cohereBusy(progress)} onClick={() => void download(model)}>Download</Button>}
          {downloads && allowUninstall && model?.status === 'Available' && <Button variant="outline" disabled={busy || cohereBusy(progress)} aria-label={`Uninstall ${cohereLabel(model)}`} onClick={async () => {
            setBusy(true); setError(''); try { await invoke('cohere_remove_model', { name: model.name }); await refresh(); onModelsChanged?.(); } catch (e) { setError(String(e)); } finally { setBusy(false); }
          }}>Uninstall</Button>}
        </div>;
      })}
    </div>}
    {cohereBusy(progress) && <p role="status" className="text-xs">{progress?.model}: {progress?.phase} {progress?.percent}% · Keep Ultra open; navigation is safe.</p>}
    {error && <p role="alert" className="text-sm text-af-danger">{error}</p>}
  </div>;
}
