 'use client';
import {useEffect,useState,useRef} from 'react';
import {librarySession} from '@/lib/library-session';
import {serverApi,connectionScope} from '@/lib/server-api';
const defaults={semanticSearchEnabled:true,defaultSearchMode:'hybrid',documentEnabled:true,imageEnabled:true,videoEnabled:false,intervalSeconds:30,skipSimilar:true,decodeDevice:'auto',gpuDevice:'',cpuFallback:true,ocrEnabled:true};
export function ServerIndexPolicySettings(){const session=librarySession();return session?<PolicyForm key={connectionScope(session)} session={session}/>:null;}
function PolicyForm({session}:{session:NonNullable<ReturnType<typeof librarySession>>}){
 const scope=connectionScope(session);const loadedRevision=useRef(-1);
 const [value,setValue]=useState(defaults),[revision,setRevision]=useState<number|null>(null),[dirty,setDirty]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const current=()=>!!librarySession()&&connectionScope(librarySession()!)===scope;
 useEffect(()=>{let active=true;async function load(){try{const doc=await serverApi.request<any>(session,'api/v1/workspace/preferences/indexing');if(active&&current()&&!dirty&&doc.revision>=loadedRevision.current){loadedRevision.current=doc.revision;setValue({...defaults,...doc.data});setRevision(doc.revision);}}catch(e){if(active&&current())setError(String(e));}}void load();const timer=setInterval(()=>void load(),5000);window.addEventListener('focus',load);return()=>{active=false;clearInterval(timer);window.removeEventListener('focus',load);};},[scope,dirty]);
 function patch(next:Partial<typeof defaults>){setDirty(true);setValue(v=>({...v,...next}));}
 async function save(){setBusy(true);setError('');try{const doc=await serverApi.request<any>(session,'api/v1/workspace/preferences/indexing','PUT',{revision,data:value});if(current()){loadedRevision.current=doc.revision;setRevision(doc.revision);setDirty(false);}}catch(e){if(current())setError(String(e)+' Reload settings if another client saved changes.');}finally{if(current())setBusy(false);}}
 const toggle=(key:'semanticSearchEnabled'|'documentEnabled'|'imageEnabled'|'videoEnabled'|'skipSimilar'|'cpuFallback'|'ocrEnabled',label:string)=><label className="flex items-center gap-3"><input type="checkbox" disabled={busy||revision===null} checked={value[key]} onChange={e=>patch({[key]:e.target.checked})}/>{label}</label>;
 return <section className="space-y-4 rounded-xl border border-af-border p-5"><h2 className="font-medium">Search and indexing options</h2><p className="text-xs text-af-text-3">Saved to your server account and shared with connected desktop clients. Local library settings stay separate. Existing files need reindexing after changes.</p>
 {toggle('semanticSearchEnabled','Semantic Search')}
 <label className="block">Default search method <select value={value.defaultSearchMode} disabled={busy||revision===null} onChange={e=>patch({defaultSearchMode:e.target.value})}>{['hybrid','keyword','semantic'].map(mode=><option key={mode} value={mode}>{mode}</option>)}</select></label>
 {toggle('documentEnabled','Index document attachments')}
 {toggle('imageEnabled','Index attached images visually')}
 {toggle('videoEnabled','Index video frames')}
 <label className="block">Frame sampling interval (seconds) <input aria-label="Frame sampling interval" type="number" min={1} max={60} value={value.intervalSeconds} disabled={busy||revision===null} onChange={e=>patch({intervalSeconds:Number(e.target.value)})}/></label>
 {toggle('skipSimilar','Skip identical sampled frames')}
 <label className="block">FFmpeg decoding device <select value={value.decodeDevice} disabled={busy||revision===null} onChange={e=>patch({decodeDevice:e.target.value})}><option value="auto">Auto</option><option value="cpu">CPU</option><option value="gpu">GPU (CUDA)</option></select></label>
 <label className="block">GPU adapter/device (optional) <input aria-label="Video GPU adapter" maxLength={32} value={value.gpuDevice} disabled={busy||revision===null} onChange={e=>patch({gpuDevice:e.target.value})}/></label>
 {toggle('cpuFallback','Allow CPU fallback if GPU decoding fails')}
 {toggle('ocrEnabled','Enable OCR for images, video frames and scanned PDF pages')}
 <p className="text-xs text-af-text-3">Server OCR requires the deployment OCR tools; FFmpeg must be installed on the server. Videos have a separate 2 GiB input limit by default, configurable by the server administrator. Video scans up to 512 frames by default and scanned PDFs up to 50 pages. Pictures and sampled frames use visual embeddings from your selected image-capable embedding endpoint. OCR adds recognized text separately. Incompatible providers fail without replacing the previous index. PDF page-image embeddings remain unavailable.</p>
 <button className="rounded border border-af-border px-3 py-2" disabled={revision===null||busy||!dirty} onClick={()=>void save()}>Save indexing settings</button>{error&&<p role="alert">{error}</p>}
 </section>;
}
