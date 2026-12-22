"use client";

import { useCallback, useEffect, useState, type ReactNode } from 'react';
import Link from 'next/link';
import { invoke } from '@tauri-apps/api/core';

type Endpoint = { id: string; kind: string; model: string };
export async function deviceAiRequest<T>(path: string, method = 'GET', body?: unknown):Promise<T> {
  const result=await invoke<T>('device_ai_request', { path, method, body: body ?? null });
  if(method==='PUT'&&(path==='api/v1/task-models/summary'||path==='api/v1/providers')){
    // Refresh consumers from the committed runtime, including an edited active endpoint.
    // Notification failure cannot turn a completed native save into a failed save.
    try {
      const config=await invoke<Record<string,unknown>|null>('api_get_model_config');
      if(config){
        if(config.provider==='custom-openai'){
          const extra=await invoke<any>('api_get_custom_openai_config');
          if(extra)Object.assign(config,{customOpenAIEndpoint:extra.endpoint,customOpenAIModel:extra.model,customOpenAIApiKey:extra.apiKey,maxTokens:extra.maxTokens,temperature:extra.temperature,topP:extra.topP});
        }
        const {emit}=await import('@/lib/desktop-events');
        await emit('model-config-updated',config);
      }
    } catch {console.warn('Model saved; model display will refresh when settings reopen.');}
  }
  return result;
}

/** Catalog edits and task activation have separate native owners. */
export function DeviceModelSource({ task, children }: {
  task: 'summary' | 'embed';
  children: ReactNode;
}) {
  const [source, setSource] = useState('');
  const [providers, setProviders] = useState<Endpoint[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const load = useCallback(async () => {
    const [providers, choice] = await Promise.all([
      deviceAiRequest<Endpoint[]>('api/v1/providers'),
      deviceAiRequest<{ source: string }>(`api/v1/task-models/${task}`),
    ]);
    return { providers, choice };
  }, [task]);

  useEffect(() => {
    let active = true;
    setSource('');
    setError('');
    void load().then(({ providers, choice }) => {
      if (active) { setProviders(providers); setSource(choice.source); }
    }).catch(error => { if (active) setError(String(error)); });
    return () => { active = false; };
  }, [load]);

  async function select(next: string) {
    setBusy(true);
    setError('');
    try {
      const config = task === 'summary'
        ? await invoke<{ model: string; provider: string }>('api_get_model_config')
        : null;
      await deviceAiRequest(`api/v1/task-models/${task}`, 'PUT', {
        source: next,
        model: next === 'local' && config?.provider === 'builtin-ai' ? config.model : null,
      });
      setSource(next);

    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }

  return <div className="space-y-5">
    <section className="space-y-3 rounded-xl border border-af-border p-5">
      <h3 className="font-medium">{task === 'summary' ? 'Summaries & Ask AI model' : 'Embedding Model'}</h3>
      <label className="block space-y-2 text-sm">
        <span className="block">Run model using</span>
        <select aria-label={`${task} model source`}
          className="block w-full rounded-xl border border-af-border bg-af-panel px-3 py-2.5"
          disabled={busy || !source} value={source} onChange={event => void select(event.target.value)}>
          {!source && <option value="" disabled>Loading models…</option>}
          <option value="local">Run on this computer</option>
          {source === 'legacy' && <option value="legacy" disabled>Existing provider — add it in AI Endpoints</option>}
          {providers.filter(provider => provider.kind === task).map(provider =>
            <option key={provider.id} value={provider.id}>{provider.id} · {provider.model}</option>)}
        </select>
      </label>
      <Link className="text-sm text-af-accent" href="/settings?section=remote&scope=device">Manage AI endpoints</Link>
      {error && <p role="alert">{error}</p>}
    </section>
    {source === 'local' && children}
  </div>;
}
