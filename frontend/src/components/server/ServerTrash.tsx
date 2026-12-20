'use client';
import {useEffect,useState} from 'react';
import type {ServerRequest} from './ServerModels';
export function ServerTrash({request,onRestore}:{request:ServerRequest;onRestore:()=>void}){
 const [rows,setRows]=useState<Array<{id:string;title:string}>>([]);const [error,setError]=useState('');const [busy,setBusy]=useState(false);
 const load=()=>request<Array<{id:string;title:string}>>('api/v1/trash').then(setRows);
 useEffect(()=>{void load().catch(e=>setError(String(e)));},[request]);
 return <section className="max-w-3xl space-y-4"><h2 className="text-2xl font-semibold">Trash</h2><p>Meeting files are retained while in Trash and count toward your storage quota.</p>{error&&<p role="alert">{error}</p>}{rows.map(row=><div className="flex items-center justify-between border-b border-af-border p-3" key={row.id}><span>{row.title}</span><button className="rounded border border-af-border p-2 disabled:opacity-50" disabled={busy} onClick={()=>{setBusy(true);void request(`api/v1/trash/${row.id}/restore`,'POST').then(load).then(onRestore).catch(e=>setError(String(e))).finally(()=>setBusy(false));}}>Restore meeting</button></div>)}</section>;
}
