'use client';
import {useEffect,useState} from 'react';
import {librarySession} from '@/lib/library-session';
import {serverApi,isNative} from '@/lib/server-api';
export function SttEndpointSelect({value,onChange,label,disabled=false}:{value?:string|null;onChange:(value:string)=>void;label:string;disabled?:boolean}){
 const session=librarySession();
 const [choices,setChoices]=useState<Array<{id:string;model:string}>>([]),[error,setError]=useState('');
 useEffect(()=>{let current=true;setChoices([]);if(session)void serverApi.request<any>(session,'api/v1/model-settings').then(v=>{if(current)setChoices((v.providers??[]).filter((p:any)=>p.kind==='stt'));}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[session]);
 return <div className="ml-3 space-y-2 rounded-xl border border-af-border p-3"><label className="block text-sm">{label}<select aria-label={label} value={value??''} disabled={disabled} onChange={e=>onChange(e.target.value)} className="mt-2 block w-full rounded-xl border border-af-border bg-af-panel p-2"><option value="">Server default</option>{choices.map(p=><option key={p.id} value={p.id}>{p.id} · {p.model}</option>)}{!!value&&!choices.some(p=>p.id===value)&&<option value={value}>{value} · unavailable</option>}</select></label><a className="text-sm text-af-accent" href="/settings?section=remote">Manage AI endpoints</a>{error&&<p role="alert">{error}</p>}</div>;
}
export function BrowserTranscriptionProcessing(){
 const [doc,setDoc]=useState<any>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false);const session=librarySession();
 useEffect(()=>{let current=true;setDoc(null);if(session)void serverApi.request<any>(session,'api/v1/workspace/preferences/stt-routing').then(d=>{if(current)setDoc(d);}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[session]);
 async function save(phase:string,id:string){if(!doc||!session)return;setBusy(true);try{setDoc(await serverApi.request(session,'api/v1/workspace/preferences/stt-routing','PUT',{revision:doc.revision,data:{...(doc.data??{}),[phase]:id||null}}));setError('');}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <section className="space-y-4 rounded-xl border border-af-border p-5"><h3 className="font-medium">Transcription processing</h3><p className="text-sm text-af-text-3">Browser recordings use the server. Choose different endpoints for live and post-call transcription.</p><SttEndpointSelect label="Live server transcription model" value={doc?.data?.live} disabled={busy||!doc} onChange={id=>void save('live',id)}/><SttEndpointSelect label="Post-call server transcription model" value={doc?.data?.post} disabled={busy||!doc} onChange={id=>void save('post',id)}/>{error&&<p role="alert">{error}</p>}</section>;
}
