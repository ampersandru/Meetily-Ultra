 'use client';
import {useEffect,useState} from 'react';
import {librarySession} from '@/lib/library-session';
import {serverApi} from '@/lib/server-api';
export function ServerAutomationSettings(){
 const session=librarySession()!;const [value,setValue]=useState({summary:true,index:true,voice:false});const [revision,setRevision]=useState<number|null>(null);const [error,setError]=useState('');const [busy,setBusy]=useState(false);
 useEffect(()=>{let active=true;void serverApi.request<any>(session,'api/v1/workspace/preferences/automation').then(d=>{if(active){setRevision(d.revision);setValue({summary:d.data?.summary!==false,index:d.data?.index!==false,voice:d.data?.voice===true});}}).catch(e=>{if(active)setError(String(e));});return()=>{active=false};},[session]);
 async function save(){setBusy(true);setError('');try{const d=await serverApi.request<any>(session,'api/v1/workspace/preferences/automation','PUT',{revision,data:value});setRevision(d.revision);}catch(e){setError(String(e));}finally{setBusy(false)}}
 return <section className="space-y-3 rounded-xl border border-af-border p-5"><h3 className="font-medium">After processing a meeting</h3><label className="flex gap-2"><input type="checkbox" checked={value.summary} onChange={e=>setValue(v=>({...v,summary:e.target.checked}))}/>Generate summary, brief, tags and automatic title</label><label className="flex gap-2"><input type="checkbox" checked={value.index} onChange={e=>setValue(v=>({...v,index:e.target.checked}))}/>Index with the server embedding model</label><p className="text-xs text-af-text-3">The server runs these stages in order after verified transfer and transcription. A configured provider is required. Typed meeting titles are retained. A desktop recording’s explicit summary opt-out is respected.</p><button disabled={revision===null||busy} onClick={()=>void save()} className="rounded border border-af-border px-3 py-2">Save automation</button>{error&&<p role="alert">{error}</p>}</section>;
}
