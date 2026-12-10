'use client';
import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Switch } from '@/components/ui/switch';
import { type CohereLabs, type CohereLabFeature, notifyCohereLabs } from '@/lib/cohere-labs';
import type { CohereModel } from '@/lib/cohere';
const features:Array<{key:CohereLabFeature;title:string;description:string}> = [
  {key:'wordSpeakerTurns',title:'Word-aware speaker turns',description:'In the original-language view after Speakers runs, split multi-speaker transcript rows for display using real word timings and speaker activity. Single named and microphone turns keep their assignments. Stored text and times stay unchanged; translations use the original rows. Split names are read-only; disable this view to edit original lines. Needs saved word timings; enables their capture for future Cohere post-call runs.'},
  {key:'shortContext',title:'Cohere short-clip context',description:'For post-call and imports, join adjacent speech windows shorter than four seconds, retaining original source audio and gaps up to one second. May help auto language detection. Existing speaker boundaries can still keep some turns short. Live recording is unchanged; choose its language explicitly for short utterances.'},
  {key:'postWordTimings',title:'Always save Cohere post-call word timings',description:'Collect timings for post-call transcription and imports even when word highlighting is off. Useful for later seeking, screenshots and word-aware speaker turns. This does not turn on highlights.'},
  {key:'longContext',title:'Longer Cohere post-call windows',description:'Try speech windows up to 35 seconds instead of 25 for post-call and imports. May improve context, but uses more memory and can delay cancellation. No change to live windows.'},
  {key:'smallBatches',title:'Cohere post-call batches',description:'Process up to two post-call/import windows together to improve GPU utilization. Uses more memory; results retain their own source and recording offsets. Live recording is unchanged.'},
  {key:'alignWhisper',title:'Whisper text with Cohere word alignment',description:'After Whisper post-call transcription or import, use the selected Cohere model to time its words without rewriting the transcript. Requires the updated helper, a downloaded model and one of Cohere’s 14 supported languages. If complete alignment fails, the job reports an error and keeps the existing transcript.'},
];
export function CohereLabsSettings() {
  const [settings,setSettings]=useState<CohereLabs|null>(null);
  const [models,setModels]=useState<CohereModel[]>([]);
  const [busy,setBusy]=useState(false);const [error,setError]=useState('');
  useEffect(()=>{let disposed=false;
    void Promise.all([invoke<CohereLabs>('get_cohere_labs'),invoke<CohereModel[]>('cohere_get_available_models')]).then(([s,m])=>{
      if(!disposed){setSettings(s);setModels(Array.isArray(m)?m:[]);}
    }).catch(e=>{if(!disposed)setError(String(e));});return()=>{disposed=true;};
  },[]);
  const save=async(command:string,args:Record<string,unknown>)=>{
    setBusy(true);setError('');try{const next=await invoke<CohereLabs>(command,args);setSettings(next);notifyCohereLabs(next);}
    catch(e){setError(String(e));}finally{setBusy(false);}
  };
  return <section className="overflow-hidden rounded-2xl border border-af-border bg-af-panel-2/40" aria-label="Cohere experiments">
    <div className="px-5 py-4"><h3 className="font-semibold">Cohere experiments</h3>
      <p className="mt-1 text-sm text-af-text-3">Optional research features. All start off. Transcription options apply to the next post-call/import job; they do not change the selected speech engine.</p></div>
    {features.map(feature=><div key={feature.key} className="flex items-start justify-between gap-4 border-t border-af-border px-5 py-4">
      <div><h4 className="text-sm font-semibold">{feature.title}</h4><p className="mt-1 text-[13px] text-af-text-3">{feature.description}</p></div>
      <Switch aria-label={feature.title} checked={!!settings?.[feature.key]} disabled={busy || !settings}
        onCheckedChange={enabled=>void save('set_cohere_lab_feature',{feature:feature.key,enabled})}/>
    </div>)}
    {settings?.alignWhisper && <div className="border-t border-af-border px-5 py-4"><label className="text-sm">Cohere alignment model
      <select aria-label="Cohere alignment model" className="ml-2 max-w-full rounded border border-af-border bg-af-panel p-2" value={settings.alignmentModel} disabled={busy}
        onChange={e=>void save('set_cohere_alignment_model',{name:e.target.value})}>
        {models.map(m=><option key={m.name} value={m.name}>{m.family==='nano'?'Nano':'Full'} · {m.quant}{m.status==='Available'?' · Downloaded':' · Download required'}</option>)}
      </select></label><p className="mt-2 text-xs text-af-text-3">Q8 or higher is recommended for timing. Download models in Transcription settings. Alignment adds another encoder pass.</p></div>}
    {error && <p role="alert" className="px-5 pb-4 text-sm text-af-danger">{error}</p>}
  </section>;
}
