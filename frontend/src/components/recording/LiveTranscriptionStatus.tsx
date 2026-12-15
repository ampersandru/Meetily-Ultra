"use client";

import {useEffect,useState} from 'react';

import {invoke} from '@tauri-apps/api/core';

import {listen} from '@tauri-apps/api/event';

interface Status {phase:string;model?:string;error?:string;gaps:Array<{start:number;end:number;reason:string}>}

export function LiveTranscriptionStatus(){

 const [status,setStatus]=useState<Status>({phase:'',gaps:[]});const [error,setError]=useState('');const [pending,setPending]=useState(false);

 useEffect(()=>{let disposed=false;let revision=0;const sub=listen<Status>('live-cohere-status',e=>{revision++;if(!disposed){setStatus(e.payload);setPending(false);}});

 void sub.then(()=>{const seen=revision;void invoke<Status>('get_live_cohere_status').then(s=>{if(!disposed&&seen===revision)setStatus(s);}).catch(()=>{});}).catch(()=>{});

 return()=>{disposed=true;void sub.then(fn=>fn()).catch(()=>{});};},[]);

 if(status.phase==='idle'||!status.gaps.length&&!['recovering','paused'].includes(status.phase))return null;

 return <aside role="status" className="mx-4 my-2 rounded-lg border border-amber-400/50 bg-af-panel p-3 text-sm">

  {status.phase==='recovering'?<p>Restarting Cohere with the same model. Recording continues; pending speech is queued.</p>:status.phase==='paused'?<><p>Live transcription needs recovery. Recording continues; the queue holds up to 64 speech chunks.</p><p className="text-xs text-af-text-3">{status.error}</p><button type="button" disabled={pending} className="mt-2 rounded border px-3 py-1" onClick={()=>{setPending(true);setError('');void invoke('restart_live_cohere').catch(e=>{setError(String(e));setPending(false);});}}>Restart transcription</button></>:null}

  {error&&<p role="alert">{error}</p>}

  {status.gaps.length>0&&<details><summary>{status.gaps.length} recent transcription gap(s) — use saved audio if available</summary>{status.gaps.map((gap,i)=><p key={i} className="text-xs">{gap.start.toFixed(1)}–{gap.end.toFixed(1)}s: {gap.reason}</p>)}</details>}

 </aside>;

}
