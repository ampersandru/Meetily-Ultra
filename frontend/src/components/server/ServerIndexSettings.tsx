 'use client';
import {ServerIndexPolicySettings} from './ServerIndexPolicySettings';
import {ServerAutomationSettings} from './ServerAutomationSettings';
import {useEffect,useState} from 'react';
import {invoke} from '@/lib/desktop-api';
import {librarySession} from '@/lib/library-session';
import {serverApi,connectionScope} from '@/lib/server-api';
function AttachmentAutoIndexSetting(){
 const session=librarySession()!;const [doc,setDoc]=useState<any>(null);const [error,setError]=useState('');const [busy,setBusy]=useState(false);
 const current=()=>!!librarySession()&&connectionScope(librarySession()!)===connectionScope(session);
 useEffect(()=>{let active=true;void serverApi.request(session,'api/v1/workspace/preferences/attachment-indexing').then(v=>{if(active&&current())setDoc(v);}).catch(e=>{if(active&&current())setError(String(e));});return()=>{active=false;};},[session]);
 async function save(enabled:boolean){setBusy(true);setError('');try{const next=await serverApi.request(session,'api/v1/workspace/preferences/attachment-indexing','PUT',{revision:doc.revision,data:{...doc.data,autoIndex:enabled,enabled}});if(current())setDoc(next);}catch(e){if(current())setError(String(e));}finally{if(current())setBusy(false);}}
 return <section className="space-y-2 rounded-xl border border-af-border p-5"><label className="flex gap-2"><input type="checkbox" disabled={!doc||busy} checked={doc?.data?.autoIndex!==false&&doc?.data?.enabled!==false} onChange={e=>void save(e.target.checked)}/>Automatically index new attachments</label><p className="text-xs text-af-text-3">After upload verification, queue document extraction and indexing with your server embedding model. Runs in background activity. Disabled AI attachments and recording sidecars are excluded. Existing files can be indexed manually.</p>{error&&<p role="alert">{error}</p>}</section>;
}
export function ServerIndexSettings(){
 const [queued,setQueued]=useState(false);
 const [stats,setStats]=useState<any>(null);const [error,setError]=useState('');
 useEffect(()=>{let active=true;const poll=()=>void Promise.all([invoke('get_embedding_index_stats'),invoke<{running:boolean}>('get_meeting_batch_status')]).then(([s,batch])=>{if(active){setStats(s);setQueued(batch.running);}}).catch(e=>{if(active)setError(String(e));});poll();const timer=setInterval(poll,5000);return()=>{active=false;clearInterval(timer);};},[]);
 return <><ServerAutomationSettings/><ServerIndexPolicySettings/><AttachmentAutoIndexSetting/><section className="space-y-3 rounded-xl border border-af-border p-5"><h2 className="font-medium">Server indexing</h2><p className="text-sm text-af-text-3">Meeting indexing runs with the server embedding model. Open a meeting’s index details to queue or inspect its index. Server AI models are managed by an administrator.</p><button className="rounded-lg border px-3 py-2" disabled={queued} onClick={()=>{if(!window.confirm('Reindex all server meetings and enabled attachments with the current embedding model?'))return;setQueued(true);void invoke('reindex_everything').catch(e=>{setError(String(e));setQueued(false);});}}>Reindex everything</button>{queued&&<p role="status">Reindex plan saved on the server. Progress is available in Batch Actions and background activity as each job starts.</p>}{error&&<p role="alert">{error}</p>}{stats&&<p>{stats.activeModelId||'No embedding model configured'} · {stats.indexedMeetings} / {stats.totalMeetings} meetings indexed</p>}</section></>;
}
