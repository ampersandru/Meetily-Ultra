'use client';
import {useEffect,useState} from 'react';
import {invoke} from '@/lib/desktop-api';
export function TinyAsrModelManager({active,onSelect,disabled=false}:{active:boolean;onSelect:()=>Promise<boolean>;disabled?:boolean}){
 const[ready,setReady]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('');
 useEffect(()=>{void invoke<boolean>('tinyasr_ready').then(setReady).catch(e=>setError(String(e)));},[]);
 return <div className="space-y-3 rounded-xl border border-af-border p-4"><h4 className="font-medium">TinyASR · CPU · optional</h4><p className="text-sm text-af-text-3">English, Russian and Ukrainian; approximately 35 MB download. Uses the selected language (English if unset). No voice identification or GPU required.</p>{error&&<p role="alert">{error}</p>}<button disabled={disabled||busy} className="rounded-lg border border-af-border px-3 py-2" onClick={()=>{setBusy(true);setError('');void (ready?onSelect():invoke('tinyasr_download').then(()=>{setReady(true);return true;})).catch(e=>setError(String(e))).finally(()=>setBusy(false));}}>{busy?'Working…':!ready?'Download TinyASR':active?'Selected':'Use TinyASR'}</button></div>
}
