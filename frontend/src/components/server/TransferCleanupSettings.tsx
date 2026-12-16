 'use client';
import {useEffect,useState} from 'react';
import {invoke} from '@/lib/desktop-api';
import type {ClientOptions} from './ClientModeSettings';
export function TransferCleanupSettings(){
 const [options,setOptions]=useState<ClientOptions|null>(null);const [busy,setBusy]=useState(false);const [error,setError]=useState('');
 useEffect(()=>{void invoke<ClientOptions>('get_meetily_client_options').then(setOptions).catch(e=>setError(String(e)));},[]);
 async function save(enabled:boolean){if(!options)return;setBusy(true);setError('');try{setOptions(await invoke<ClientOptions>('save_meetily_client_options',{options:{...options,delete_after_upload:enabled}}));}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <section className="space-y-3 rounded-xl border border-af-border p-5"><h3 className="font-medium">After server transfer</h3>{error&&<p role="alert">{error}</p>}<label className="flex gap-3 text-sm"><input type="checkbox" disabled={busy||!options} checked={!!options?.delete_after_upload} onChange={e=>void save(e.target.checked)}/>Delete transferred meeting files from this computer after server verification</label><p className="text-sm text-af-text-3">Off by default. Applies to new recordings and new manual transfers. Only unchanged files inside the meeting’s own recording folder are removed after the server confirms matching copies. Local meeting text, shared attachments and untransferred files stay on this computer.</p></section>;
}
