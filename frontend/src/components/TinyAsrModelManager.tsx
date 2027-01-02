'use client';
import {useEffect,useState} from 'react';
import {AudioLines} from 'lucide-react';
import {invoke} from '@/lib/desktop-api';
import {Button} from './ui/button';
import {TranscriptionCardHeader} from './TranscriptionCardHeader';
export function TinyAsrModelManager({active,onSelect,disabled=false,mode='live'}:{active:boolean;onSelect:()=>Promise<boolean>;disabled?:boolean;mode?:'live'|'post-call'}){
 const[ready,setReady]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('');
 useEffect(()=>{void invoke<boolean>('tinyasr_ready').then(value=>setReady(value===true)).catch(e=>setError(String(e)));},[]);
 const choose=()=>{if(!ready||disabled||busy)return;setBusy(true);setError('');void onSelect().catch(e=>setError(String(e))).finally(()=>setBusy(false));};
 return <div role={ready?'button':undefined} tabIndex={ready?0:undefined} aria-label={'TinyASR for '+mode} aria-pressed={active}
  className={'space-y-4 rounded-xl border p-4 transition-colors '+(active?'border-[var(--af-accent)] bg-[var(--af-accent-soft)] ring-1 ring-af-accent/50':'border-[var(--af-border-strong)] bg-[var(--af-panel-2)]')+(ready&&!disabled?' cursor-pointer hover:border-[var(--af-accent)]':'')}
  onClick={choose} onKeyDown={e=>{if(e.target===e.currentTarget&&(e.key==='Enter'||e.key===' ')){e.preventDefault();choose();}}}>
  <TranscriptionCardHeader title="TinyASR" description="Lightweight streaming and post-call transcription. English, Russian and Ukrainian with word timestamps; choose one language explicitly." icon={AudioLines} badges={['CPU','Optional']} active={active} available={ready} mode={mode}/>
  {error&&<p role="alert" className="text-sm text-af-danger">{error}</p>}
  {ready?<p className="text-xs text-[var(--af-text-3)]">Using TinyASR en/ru/uk · approximately 35 MB download · no GPU required.</p>
   :<Button type="button" variant="outline" className="w-full" disabled={disabled||busy} onClick={e=>{e.stopPropagation();setBusy(true);setError('');void invoke('tinyasr_download').then(()=>setReady(true)).catch(e=>setError(String(e))).finally(()=>setBusy(false));}}>{busy?'Downloading TinyASR…':'Install TinyASR for post-call or live use'}</Button>}
 </div>;
}
