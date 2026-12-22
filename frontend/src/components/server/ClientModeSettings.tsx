'use client';
import {SttEndpointSelect,BrowserTranscriptionProcessing} from './SttEndpointSelect';
import {librarySession} from '@/lib/library-session';
import {useEffect,useState} from 'react';
import {isNative} from '@/lib/server-api';
import {invoke} from '@/lib/desktop-api';
export interface ClientOptions{enabled:boolean;auto_upload:boolean;delete_after_upload?:boolean;live:'local'|'server'|'off';post:'local'|'server';live_provider?:string|null;post_provider?:string|null}
export function ClientModeSettings({localSettings}:{localSettings?:(options:ClientOptions)=>React.ReactNode}={}){
 const [options,setOptions]=useState<ClientOptions|null>(null);const [error,setError]=useState('');const [busy,setBusy]=useState(false);
 useEffect(()=>{let active=true;void invoke<ClientOptions>('get_meetily_client_options').then(o=>{if(active)setOptions(o);}).catch(e=>{if(active)setError(String(e));});return()=>{active=false;};},[]);
 async function save(next:ClientOptions){setBusy(true);setError('');try{setOptions(await invoke<ClientOptions>('save_meetily_client_options',{options:{...next,enabled:true}}));window.dispatchEvent(new Event('meetily-client-options-changed'));}catch(e){setError(String(e));}finally{setBusy(false);}}
 if(!librarySession())return null;
 return <section className="space-y-3 rounded-xl border border-af-border p-5 text-sm text-af-text-2"><h3 className="font-medium text-af-text">Transcription processing</h3>{error&&<p role="alert">{error}</p>}{options&&<>
 <p>Choose where live and post-call transcription run. Capture devices stay on this computer; saved meetings stay on the connected server.</p>
 <label className="flex items-center justify-between gap-3">Live transcription<select disabled={busy} className="rounded border border-af-border bg-af-panel p-2" value={options.live} onChange={e=>void save({...options,live:e.target.value as ClientOptions['live']})}><option value="local">Local model</option><option value="server">Server · experimental</option><option value="off">Off · save audio only</option></select></label>
 {options.live==='server'&&<SttEndpointSelect label="Live server transcription model" value={options.live_provider} disabled={busy} onChange={id=>void save({...options,live_provider:id||null})}/>}
 <label className="flex items-center justify-between gap-3">Post-call transcription<select disabled={busy} className="rounded border border-af-border bg-af-panel p-2" value={options.post} onChange={e=>void save({...options,post:e.target.value as ClientOptions['post']})}><option value="local">Process locally, then upload</option><option value="server">Upload, then process on server</option></select></label>
 {options.post==='server'&&<SttEndpointSelect label="Post-call server transcription model" value={options.post_provider} disabled={busy} onChange={id=>void save({...options,post_provider:id||null})}/>}
 <label className="flex gap-2"><input type="checkbox" disabled={busy} checked={options.auto_upload} onChange={e=>void save({...options,auto_upload:e.target.checked})}/>Automatically upload after local post-call processing</label>
 <p className="text-xs text-af-text-3">Remote live mode keeps local capture and source labels. If the network or selected STT provider fails, audio continues saving; no local model is silently substituted. Remote post-call mode always queues the completed files. Your server account at recording start remains the destination.</p>
 {options&&(options.live==='local'||options.post==='local')&&localSettings?.(options)}
 </>}</section>;
}

export function ClientTranscriptionSettings(){return isNative()?<ClientModeSettings/>:<BrowserTranscriptionProcessing/>;}
