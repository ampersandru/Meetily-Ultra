 'use client';
import {useEffect,useState} from 'react';
import type {ServerRequest} from './ServerModels';
const GIB=1024**3;
export function ServerStoragePolicy({request,userId}:{request:ServerRequest;userId:string}){
 const [amount,setAmount]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false),[ready,setReady]=useState(false);
 useEffect(()=>{let current=true;void request<any>(`api/v1/users/${userId}/storage-policy`).then(p=>{if(current){setAmount(String(p.quota_bytes/GIB));setReady(true);}}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[request,userId]);
 async function save(reset=false){setBusy(true);setError('');try{const bytes=Math.round(Number(amount)*GIB);if(!reset&&(!amount.trim()||!Number.isFinite(bytes)||bytes<0||bytes>100*1024*GIB))throw new Error('Enter a quota from 0 to 102400 GiB.');const policy=await request<any>(`api/v1/users/${userId}/storage-policy`,'PUT',{quota_bytes:reset?null:bytes});setAmount(String(policy.quota_bytes/GIB));}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <div className="space-y-2 rounded border border-af-border p-3"><label className="block text-sm">Storage quota (GiB)<input aria-label="Storage quota in GiB" className="ml-3 w-32 rounded border border-af-border bg-af-panel p-2" type="number" min="0" max="102400" step="any" value={amount} disabled={!ready||busy} onChange={e=>setAmount(e.target.value)}/></label><p className="text-xs text-af-text-3">Counts reserved uploads, meetings, group files and Trash. Lowering the quota never deletes files; it blocks new reservations above the limit. Existing reserved uploads can finish. Zero blocks new reservations.</p><div className="flex gap-3"><button disabled={!ready||busy} onClick={()=>void save()}>Save quota</button><button disabled={!ready||busy} onClick={()=>void save(true)}>Use server default</button></div>{error&&<p role="alert">{error}</p>}</div>;
}
