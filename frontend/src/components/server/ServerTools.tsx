'use client';
import {useCallback,useEffect,useState} from 'react';
import {useRouter} from 'next/navigation';
import {serverApi,connectionScope,isNative,type Transfer} from '@/lib/server-api';
import {librarySession,setLibrarySession,activateLocal} from '@/lib/library-session';
import {browserTakes,uploadBrowserTake,importBrowserFiles,type BrowserTake} from '@/lib/browser-meetings';
import {announceChange} from '@/lib/workspace-api';
import {BrowserLabsSettings} from './BrowserLabsSettings';
import {ServerIndexSettings} from './ServerIndexSettings';
import {ServerModels} from './ServerModels';
import {ServerPassword} from './ServerPassword';
import {ServerTrash} from './ServerTrash';
import {ClientModeSettings} from './ClientModeSettings';
import {ServerUsers} from './ServerUsers';
import {ThemePicker} from '@/components/settings/ThemePicker';
import {Button} from '@/components/ui/button';

export function ServerTools({tab}:{tab:'settings'|'transfers'|'trash'}){
 const session=librarySession()!;const router=useRouter();const [error,setError]=useState('');const [notice,setNotice]=useState('');const [takes,setTakes]=useState<BrowserTake[]>([]);const [transfers,setTransfers]=useState<Transfer[]>([]);const [busy,setBusy]=useState(false);
 const request=useCallback(<T,>(path:string,method='GET',body?:unknown)=>serverApi.request<T>(session,path,method,body),[session]);
 const refresh=useCallback(async()=>{if(isNative())setTransfers(await serverApi.transfers());else setTakes(await browserTakes(connectionScope(session)));},[session]);
 useEffect(()=>{if(tab!=='transfers')return;void refresh().catch(e=>setError(String(e)));const timer=setInterval(()=>void refresh().catch(()=>{}),3000);return()=>clearInterval(timer);},[tab,refresh]);
 async function upload(take:BrowserTake){setBusy(true);setError('');try{const id=await uploadBrowserTake(session,take,setNotice);announceChange('meetings');await refresh();router.push(`/meeting-details?id=${id}`);}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <div className="h-full overflow-auto p-6 md:p-10"><div className="mx-auto max-w-4xl space-y-6"><header><h1 className="text-2xl font-semibold">{tab==='settings'?'Settings':tab==='trash'?'Trash':'Transfers & offline'}</h1><p className="mt-1 text-sm text-af-text-3">{session.address} · {session.user.username}</p></header>{error&&<p role="alert">{error}</p>}{notice&&<p role="status">{notice}</p>}{tab==='settings'?<><section className="rounded-xl border border-af-border p-5"><h2 className="font-medium">General</h2><ThemePicker/><div className="mt-3 flex gap-2">{isNative()&&<Button variant="outline" onClick={()=>void activateLocal().then(()=>router.push('/'))}>Use Local</Button>}<Button variant="outline" onClick={()=>void serverApi.logout().then(()=>{setLibrarySession(null,false);router.replace('/server');}).catch(e=>setError(String(e)))}>Sign out</Button></div></section>{isNative()&&<ClientModeSettings/>}<BrowserLabsSettings/><ServerIndexSettings/><ServerPassword request={request} onChanged={()=>{setLibrarySession(null,false);router.replace('/server');}}/>{session.user.role==='admin'&&<><ServerModels request={request}/><ServerUsers request={request}/></>}</>:tab==='trash'?<ServerTrash request={request} onRestore={()=>announceChange('meetings')}/>:<><p className="text-sm text-af-text-3">Recordings stay on this device until the server confirms the completed upload.</p>{!isNative()&&<label className="block rounded-xl border border-af-border p-5">Import audio or attachments<input className="mt-3 block" type="file" multiple disabled={busy} onChange={e=>{const files=e.target.files;if(files?.length)void importBrowserFiles(session,files,files[0].name).then(upload).catch(e=>setError(String(e)));}}/></label>}{takes.map(take=><div key={take.id} className="flex items-center gap-4 rounded-xl border border-af-border p-4"><span className="flex-1">{take.title} · {take.state}</span><Button variant="outline" disabled={busy||take.state==='uploaded'} onClick={()=>void upload(take)}>Upload / resume</Button></div>)}{transfers.map(t=><div className="rounded-xl border border-af-border p-4" key={t.id}>{t.title} · {t.state}<p className="text-xs text-af-text-3">{t.error}</p>{t.cleanup_status&&<p className="text-xs text-af-text-3">{t.cleanup_status}</p>}</div>)}</>}</div></div>;
}
